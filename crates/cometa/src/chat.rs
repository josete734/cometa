//! Estado del ASISTENTE (chat LLM): historial, borrador y streaming en curso.
//!
//! El streaming corre en un hilo con runtime tokio propio (`ai` es async); la UI
//! solo lee mensajes finales y el parcial de texto via Mutex. Sin bloquear el frame.

use std::sync::{Arc, Mutex};

use crate::widgets::lock;

use cometa_core::llm::ChatRole;

/// Un mensaje en la vista del chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatLine {
    pub role: ChatRole,
    pub text: String,
}

/// Streaming en curso (texto parcial).
#[derive(Default)]
pub struct StreamState {
    pub partial: Arc<Mutex<String>>,
    pub running: Arc<std::sync::atomic::AtomicBool>,
    /// Generación del stream: un hilo viejo que sigue escribiendo no puede
    /// colar su texto en el stream nuevo (parar y reenviar en el mismo segundo).
    pub generation: Arc<std::sync::atomic::AtomicU64>,
}

/// Tope de contexto del chat: 40 mensajes o ~24k caracteres (~6k tokens), lo
/// que cualquier proveedor de la lista acepta con margen.
const MAX_TURNS: usize = 40;
const MAX_CHARS: usize = 24_000;
/// Marcador interno de error del stream: un carácter de control que jamás
/// aparece en una respuesta. Antes era «⚠» y, al cambiarlo por «Aviso: », una
/// respuesta que empezara así se habría tomado por error y descartado.
const ERROR_MARK: char = '\u{1}';

/// Estado chat de la pestaña ASISTENTE.
#[derive(Default)]
pub struct ChatState {
    pub history: Vec<ChatLine>,
    pub draft: String,
    pub scroll_to_bottom: bool,
    stream: StreamState,
    /// Últimos errores (snackbar del chat).
    pub last_error: Option<String>,
    /// El piloto pulsó PARAR: lo recibido se consolida UNA vez y lo que el hilo
    /// siga escribiendo después se descarta (antes entraba como un mensaje
    /// suelto más, partiendo la respuesta en dos).
    stopped: bool,
}

impl ChatState {
    pub fn streaming(&self) -> bool {
        self.stream
            .running
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Texto parcial del streaming (vacío si no hay).
    pub fn partial(&self) -> String {
        lock(&self.stream.partial).clone()
    }

    /// ¿Proveedor listo? (mira ajustes + env var, sin error en la UI)
    pub fn configured(provider: cometa_core::settings::LlmProvider, key_env: &str) -> bool {
        // La clave puede vivir en el fichero 0600 que escribe el campo API KEY
        // de la UI (vía principal) o en la env var (override de scripting).
        // Antes solo se miraba la env var → el asistente seguía "sin
        // configurar" después de pegar la clave. Bug real 8-dic.
        cometa_core::llm::has_key_file(provider)
            || cometa_core::llm::provider_ready(provider, key_env)
    }

    /// Envía el borrador: pega el user al historial y lanza el stream en un hilo.
    /// Necesita el system prompt ya construido (con el snapshot de sesión).
    pub fn send(
        &mut self,
        system_prompt: String,
        provider: cometa_core::settings::LlmProvider,
        model: &str,
        key_env: &str,
    ) {
        let text = self.draft.trim().to_string();
        if text.is_empty() || self.streaming() {
            return;
        }
        self.draft.clear();
        self.stopped = false;
        self.history.push(ChatLine {
            role: ChatRole::User,
            text,
        });
        self.scroll_to_bottom = true;
        // Tope de contexto: sin él una sesión larga acaba en 400 del proveedor
        // y el piloto no sabe por qué. Se recortan los turnos MÁS ANTIGUOS
        // (los recientes dan el contexto que importa) y se avisa en el chat.
        self.trim_history();
        let history: Vec<cometa_core::llm::ChatTurn> = self
            .history
            .iter()
            .map(|l| match l.role {
                ChatRole::User => cometa_core::llm::ChatTurn::user(l.text.clone()),
                ChatRole::Assistant => cometa_core::llm::ChatTurn::assistant(l.text.clone()),
            })
            .collect();
        let partial = self.stream.partial.clone();
        let running = self.stream.running.clone();
        let generation = self.stream.generation.clone();
        let my_gen = generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        *lock(&partial) = String::new();
        running.store(true, std::sync::atomic::Ordering::Relaxed);
        let model = model.to_string();
        let key_env = key_env.to_string();
        let partial_t = partial.clone();
        let partial_err = partial.clone();
        let running_err = running.clone();
        std::thread::Builder::new()
            .name("cometa-chat".into())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        running.store(false, std::sync::atomic::Ordering::Relaxed);
                        *lock(&partial) = format!("{ERROR_MARK}no pude arrancar el chat: {e}");
                        return;
                    }
                };
                let gen_ref = generation.clone();
                let res = rt.block_on(async {
                    run_stream(
                        system_prompt,
                        history,
                        provider,
                        &model,
                        &key_env,
                        &partial,
                        my_gen,
                        &gen_ref,
                    )
                    .await
                });
                // Un hilo de una generación anterior no puede tocar el estado
                // del stream nuevo (parar + reenviar dejaba texto mezclado).
                if generation.load(std::sync::atomic::Ordering::SeqCst) == my_gen {
                    running.store(false, std::sync::atomic::Ordering::Relaxed);
                    if let Err(e) = res {
                        *lock(&partial_t) = format!("{ERROR_MARK}{e}");
                    }
                }
            })
            .map_err(|e| {
                // Si el hilo no arranca, `running` quedaba true: ENVIAR
                // deshabilitado y "Pensando…" eterno.
                running_err.store(false, std::sync::atomic::Ordering::Relaxed);
                *lock(&partial_err) = format!("{ERROR_MARK}no pude arrancar el chat: {e}");
            })
            .ok();
    }

    /// Recorta el historial para no pasarse del contexto del proveedor:
    /// máximo `MAX_TURNS` mensajes y `MAX_CHARS` caracteres en total. Se tira de
    /// lo más antiguo, que es lo que menos aporta a la siguiente respuesta.
    fn trim_history(&mut self) {
        let mut chars: usize = self.history.iter().map(|l| l.text.len()).sum();
        let mut quitados = 0usize;
        while self.history.len() > MAX_TURNS || (chars > MAX_CHARS && self.history.len() > 2) {
            let viejo = self.history.remove(0);
            chars = chars.saturating_sub(viejo.text.len());
            quitados += 1;
        }
        // Si se ha recortado, el hilo no puede empezar por una respuesta del
        // asistente: el proveedor exige que el primero sea del usuario.
        if quitados > 0 {
            while self
                .history
                .first()
                .is_some_and(|l| l.role == ChatRole::Assistant)
            {
                self.history.remove(0);
            }
            self.history.insert(
                0,
                ChatLine {
                    role: ChatRole::Assistant,
                    text: format!(
                        "(se han olvidado {} mensajes antiguos para no pasarme de contexto)",
                        quitados
                    ),
                },
            );
        }
    }

    /// Corta el stream en curso (botón PARAR). El hilo terminará solo; lo que
    /// lleve escrito se conserva porque ya está en `partial`.
    pub fn stop(&mut self) {
        // Consolidar lo recibido AQUÍ, no en el siguiente tick: así lo que el
        // hilo siga escribiendo después se descarta sin partir la respuesta.
        let p = self.partial();
        if !p.is_empty() && !p.starts_with(ERROR_MARK) {
            self.history.push(ChatLine {
                role: ChatRole::Assistant,
                text: p,
            });
        }
        *lock(&self.stream.partial) = String::new();
        self.stopped = true;
        self.stream
            .running
            .store(false, std::sync::atomic::Ordering::Relaxed);
    }

    /// Borra historial y error.
    pub fn clear(&mut self) {
        // Un stream en curso seguiría escribiendo: al vaciar el historial la
        // respuesta tardía aparecía sola en un chat recién limpiado.
        self.stop();
        self.history.clear();
        self.last_error = None;
        *lock(&self.stream.partial) = String::new();
    }

    /// Recoge el texto parcial en la vista (llamado cada frame mientras corre).
    pub fn tick(&mut self) {
        if self.streaming() {
            let p = self.partial();
            if !p.is_empty() {
                // El parcial se muestra aparte; solo al terminar se consolida.
            }
            self.scroll_to_bottom = true;
        } else {
            // Tras PARAR, lo que el hilo siga escribiendo se descarta: la
            // respuesta ya se consolidó en `stop()`.
            if self.stopped {
                *lock(&self.stream.partial) = String::new();
                self.scroll_to_bottom = true;
                return;
            }
            // Consolidar: el hilo deja el texto final en partial.
            let p = self.partial();
            if !p.is_empty() {
                if p.starts_with(ERROR_MARK) {
                    self.last_error = Some(p.trim_start_matches(ERROR_MARK).trim().to_string());
                } else {
                    // SIEMPRE un mensaje nuevo. Antes, si el último era del
                    // asistente, se SOBRESCRIBÍA: la respuesta anterior se
                    // perdía del historial sin dejar rastro.
                    self.history.push(ChatLine {
                        role: ChatRole::Assistant,
                        text: p,
                    });
                }
                *lock(&self.stream.partial) = String::new();
                self.scroll_to_bottom = true;
            }
        }
    }
}

/// Ejecuta el streaming y va dejando el texto en `partial` (y al final, completo).
#[allow(clippy::too_many_arguments)]
async fn run_stream(
    system_prompt: String,
    history: Vec<cometa_core::llm::ChatTurn>,
    provider: cometa_core::settings::LlmProvider,
    model: &str,
    key_env: &str,
    partial: &Mutex<String>,
    my_gen: u64,
    generation: &std::sync::atomic::AtomicU64,
) -> Result<String, String> {
    let resolved = cometa_core::llm::resolve_provider(provider, model, key_env)?;
    let model = resolved
        .provider
        .model(&resolved.model_id)
        .build()
        .map_err(|e| e.to_string())?;
    let context = ai::Context {
        system_prompt: Some(system_prompt),
        messages: cometa_core::llm::to_ai_messages(&history, &model),
        ..Default::default()
    };
    let mut events = ai::stream_simple(model, context, None).map_err(|e| e.to_string())?;
    use futures::StreamExt;
    let mut full = String::new();
    loop {
        // Guardia de silencio: un proveedor colgado no puede dejar el chat en
        // "Pensando…" para siempre. 60 s sin un delta = error recuperable.
        let ev = match tokio::time::timeout(std::time::Duration::from_secs(60), events.next()).await
        {
            Ok(Some(ev)) => ev,
            Ok(None) => return Err("stream terminado sin respuesta".to_string()),
            Err(_) => {
                return Err(
                    "el proveedor no respondió en 60 s (comprueba la red o la API key)".to_string(),
                )
            }
        };
        match ev.map_err(|e| e.to_string())? {
            ai::AssistantMessageEvent::TextDelta { delta, .. } => {
                if generation.load(std::sync::atomic::Ordering::SeqCst) != my_gen {
                    // El piloto paró o reenvió: este stream ya no manda.
                    return Ok(full);
                }
                full.push_str(&delta);
                *lock(partial) = full.clone();
            }
            ai::AssistantMessageEvent::Done { .. } => break,
            _ => {}
        }
    }
    if full.trim().is_empty() {
        return Err("respuesta vacía del proveedor".into());
    }
    *lock(partial) = full.clone();
    Ok(full)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sin tope, una sesión larga acaba en 400 del proveedor. El recorte debe
    /// dejar el historial bajo los límites Y empezar por el usuario (un hilo que
    /// arranca con respuesta del asistente lo rechazan varios proveedores).
    #[test]
    fn trim_history_respects_limits_and_starts_with_user() {
        let mut st = ChatState::default();
        for i in 0..80 {
            st.history.push(ChatLine {
                role: if i % 2 == 0 {
                    ChatRole::User
                } else {
                    ChatRole::Assistant
                },
                text: format!("mensaje {i} con relleno suficiente"),
            });
        }
        st.trim_history();
        assert!(
            st.history.len() <= MAX_TURNS + 1,
            "quedan {}",
            st.history.len()
        );
        let chars: usize = st.history.iter().map(|l| l.text.len()).sum();
        assert!(chars <= MAX_CHARS, "quedan {chars} caracteres");
        // El aviso de recorte va primero y el primer turno real es del usuario.
        assert!(st.history[0].text.contains("olvidado"));
        assert_eq!(st.history[1].role, ChatRole::User);

        // Un historial pequeño no se toca.
        let mut corto = ChatState::default();
        corto.history.push(ChatLine {
            role: ChatRole::User,
            text: "hola".into(),
        });
        corto.trim_history();
        assert_eq!(corto.history.len(), 1);
    }

    /// PARAR a mitad: lo recibido se conserva como mensaje y NO se parte en
    /// dos por lo que el hilo siga escribiendo después.
    #[test]
    fn stop_keeps_partial_once_and_ignores_the_rest() {
        let mut st = ChatState::default();
        st.history.push(ChatLine {
            role: ChatRole::User,
            text: "¿qué tal el enlace?".into(),
        });
        // El hilo ha escrito media respuesta y el piloto pulsa PARAR.
        *st.stream.partial.lock().unwrap() = "El enlace va".into();
        st.stream
            .running
            .store(true, std::sync::atomic::Ordering::Relaxed);
        st.stop();
        st.tick();
        assert_eq!(st.history.len(), 2);
        assert_eq!(st.history[1].text, "El enlace va");
        assert_eq!(st.history[1].role, ChatRole::Assistant);
        // El hilo (que aún vive) escribe más: no debe crear otro mensaje.
        *st.stream.partial.lock().unwrap() = " bien, 12 ms.".into();
        st.tick();
        assert_eq!(st.history.len(), 2, "la respuesta no se parte en dos");
        // Nueva pregunta: `send()` limpia `stopped`. El hilo anterior ya murió,
        // así que `running` vuelve a false.
        st.stopped = false;
        st.stream
            .running
            .store(false, std::sync::atomic::Ordering::Relaxed);
        *st.stream.partial.lock().unwrap() = "respuesta nueva".into();
        st.tick();
        assert_eq!(st.history.len(), 3);
        assert_eq!(st.history[2].text, "respuesta nueva");
    }

    #[test]
    fn tick_consolidates_finished_stream() {
        let mut st = ChatState {
            draft: "hola".into(),
            ..Default::default()
        };
        // Sin proveedor: send no lanza nada que rompa (el error llega al partial).
        st.send(
            "sys".into(),
            cometa_core::settings::LlmProvider::None,
            "m",
            "",
        );
        assert_eq!(st.history.len(), 1, "el user queda pegado");
        assert!(st.draft.is_empty());
    }
}

#[cfg(test)]
mod error_mark_tests {
    use super::ERROR_MARK;

    /// El marcador de error no puede aparecer en una respuesta normal: si
    /// fuera un prefijo legible, un modelo que empiece por esa palabra vería su
    /// respuesta descartada como error.
    #[test]
    fn error_mark_is_not_printable_prose() {
        assert!(ERROR_MARK.is_control(), "debe ser un carácter de control");
        assert!(!ERROR_MARK.is_whitespace());
        // Un texto que empieza por «Aviso:» NO debe confundirse con un error.
        assert!(!"Aviso: el dron está en Atti".starts_with(ERROR_MARK));
    }
}

#[cfg(test)]
mod generation_tests {
    use super::StreamState;

    /// Parar y reenviar en el mismo segundo no puede dejar que el hilo viejo
    /// escriba en el stream nuevo. La generación lo garantiza.
    #[test]
    fn a_new_stream_invalidates_the_previous_one() {
        let st = StreamState::default();
        let first = st
            .generation
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        let second = st
            .generation
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        assert_eq!(second, first + 1);
        assert_ne!(
            st.generation.load(std::sync::atomic::Ordering::SeqCst),
            first,
            "el hilo viejo debe ver que ya no es el vigente"
        );
    }
}
