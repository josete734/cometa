//! Instancia única: mutex con nombre en Windows y flock de un fichero de bloqueo en
//! macOS/Linux. Una segunda instancia restauraría los perfiles Wi-Fi que la primera
//! acaba de pausar, así que se cierra sin tocar nada.

use std::path::Path;

/// Se mantiene viva toda la vida del proceso: al soltarla se libera el bloqueo.
pub struct InstanceGuard {
    #[allow(dead_code)]
    file: Option<std::fs::File>,
    #[cfg(windows)]
    mutex: *mut core::ffi::c_void,
}

// El handle del mutex es del proceso y se usa desde el hilo principal.
unsafe impl Send for InstanceGuard {}

#[cfg(windows)]
impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if !self.mutex.is_null() {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.mutex);
            }
            self.mutex = std::ptr::null_mut();
        }
    }
}

/// None = otra Cometa ya está abierta.
pub fn acquire(dir: &Path) -> Option<InstanceGuard> {
    let _ = std::fs::create_dir_all(dir);
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{
            CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS,
        };
        use windows_sys::Win32::System::Threading::CreateMutexW;
        let name: Vec<u16> = "Local\\cometa-rs\0".encode_utf16().collect();
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        let err = unsafe { GetLastError() };
        if handle.is_null() {
            // Otro fallo de la API no bloquea el arranque.
            return Some(InstanceGuard {
                file: None,
                mutex: std::ptr::null_mut(),
            });
        }
        if err == ERROR_ALREADY_EXISTS {
            unsafe { CloseHandle(handle) };
            return None;
        }
        if err == ERROR_ACCESS_DENIED {
            // El mutex es de una Cometa abierta como administrador: no bloquear.
            unsafe { CloseHandle(handle) };
            return Some(InstanceGuard {
                file: None,
                mutex: std::ptr::null_mut(),
            });
        }
        return Some(InstanceGuard {
            file: None,
            mutex: handle,
        });
    }
    #[cfg(not(windows))]
    {
        let path = dir.join("cometa-rs.lock");
        let file = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .ok()?;
        match file.try_lock() {
            Ok(()) => Some(InstanceGuard { file: Some(file) }),
            Err(std::fs::TryLockError::WouldBlock) => None,
            // Un fallo raro del bloqueo no debe impedir abrir la app.
            Err(_) => Some(InstanceGuard { file: Some(file) }),
        }
    }
}
