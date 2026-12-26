# Licencias de terceros

Cometa se distribuye bajo **GPL-3.0-only** (ver `LICENSE`). Usa este software y estos datos de terceros.

## Interfaz

- **Preact** y **Preact Signals** (MIT) y **MapLibre GL JS** (BSD de 3 cláusulas). Los avisos completos están en [interface-licenses.md](crates/cometa/assets/ui/interface-licenses.md), que se genera al compilar la interfaz.
- **Tailwind CSS** (MIT, © Tailwind Labs, Inc.). De él salen los estilos compilados.
- **Lucide**. Los iconos, con [licencias ISC y MIT](crates/cometa/assets/grafito/Lucide.txt).
- **Big Shoulders**. © 2019 The Big Shoulders Project Authors, https://github.com/xotypeco/big_shoulders. [SIL Open Font License 1.1](crates/cometa/assets/fonts/OFL-BigShoulders.txt).
- **Geist** y **Geist Mono** (interfaz y grabación). © The Geist Project Authors, https://github.com/vercel/geist-font. [SIL Open Font License 1.1](crates/cometa/assets/fonts/OFL.txt).
- **Inter** (panel web). © 2020 The Inter Project Authors, desde [Google Fonts](https://github.com/google/fonts/tree/main/ofl/inter), generada con FontTools. [SIL Open Font License 1.1](crates/cometa/assets/fonts/OFL-Inter.txt).

## Aplicación

- **Ventana e interfaz local**: **wry** (Apache-2.0 o MIT), **tao** (Apache-2.0), **muda** (Apache-2.0 o MIT, solo Mac) y **tungstenite** (MIT o Apache-2.0). En Windows la página la dibuja Microsoft Edge WebView2, que no se distribuye con Cometa.
- **PMTiles** (MIT o Apache-2.0) para los mapas guardados y **tiny-skia** (BSD de 3 cláusulas) para dibujarlos.
- **whisper.cpp** (MIT, © The ggml authors), mediante **whisper-rs** (Unlicense), para la voz.
- **serialport** (MPL-2.0) para los puertos serie.
- El resto de crates de Rust de `Cargo.lock` (tokio, reqwest, rustls, serde, ort, btleplug, gilrs, mavlink, image, ab_glyph, qrcode, rfd y otros) usan sobre todo MIT o Apache-2.0; algunos, BSD, ISC, Zlib, MPL-2.0, Unicode-3.0, CDLA-Permissive-2.0, Unlicense o WTFPL. `cargo about` genera la lista completa.

## Bibliotecas incluidas en los paquetes

- **FFmpeg 9.1 para Windows**, compilación «win64-gpl-shared» de BtbN (https://github.com/BtbN/FFmpeg-Builds). Es **GPL**; su código está en https://github.com/FFmpeg/FFmpeg y la compilación exacta se fija en `.github/workflows/build-artifact.yml`. El paquete portátil usa esas DLL e incluye su licencia.
- **FFmpeg 9.1 para Mac**. Bibliotecas dinámicas bajo LGPL 2.1 o posterior. `Cometa.app/Contents/Resources/Licenses` contiene el código fuente original, la licencia, las instrucciones de compilación y el parche de `avfoundation` aplicado (`FFmpeg-patches.txt`). This software is based in part on the work of the Independent JPEG Group.
- **ONNX Runtime 1.32.0** para CPU, MIT, © Microsoft Corporation. El [paquete oficial](https://pypi.org/project/onnxruntime/1.32.0/) se verifica por SHA-256. Los paquetes incluyen la licencia y los avisos de terceros.
- **DirectML**, © Microsoft Corporation, no se incluye. En Windows, si lo pides en **Visión › Tarjeta gráfica**, Cometa descarga [onnxruntime-directml 1.24.4](https://pypi.org/project/onnxruntime-directml/1.24.4/) y comprueba su SHA-256. `DirectML.dll` tiene [su propia licencia](https://www.nuget.org/packages/Microsoft.AI.DirectML/1.15.4/License) y el ONNX Runtime que lo usa es MIT.

## Mapas y terreno

- **OpenStreetMap**. Datos © [colaboradores de OpenStreetMap](https://www.openstreetmap.org/copyright), [Open Database License 1.0](https://opendatacommons.org/licenses/odbl/1-0/). Las zonas guardadas se extraen, cuando las pides, de las [compilaciones diarias de Protomaps](https://maps.protomaps.com/builds/).
- **Relieve**: teselas Terrarium de Mapzen en AWS. Europa usa datos de Copernicus financiados por la Unión Europea (capas EU-DEM); también SRTM, cortesía del U.S. Geological Survey. [Atribuciones completas](https://github.com/tilezen/joerd/blob/master/docs/attribution.md).
- **Fotos aéreas y topográfico**: servicios del IGN/CNIG, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) a través de scne.es. La capa de cubiertas de Cataluña es [ICGC, Cobertes del sòl 2024](https://www.icgc.cat/es/Geoinformacion-y-mapas/Servicios-en-linea-Geoservicios/WMS-Cubiertas-del-suelo), CC BY 4.0.
- **Natural Earth** (dominio público): el mapa del mundo y los países del buscador, incluidos en el ejecutable. Lo regenera `scripts/build-overview.py`.
- **GeoNames**: los pueblos y ciudades del buscador, © [GeoNames](https://www.geonames.org/), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Selección de los datos del 23 de diciembre de 2026, incluida en el ejecutable (`crates/core/assets/towns.tsv.gz`). La regenera `scripts/build-towns.py`.

## Simulador

- **Ortofoto PNOA** de una dehesa al norte de Madrid (`crates/core/assets/demo-ortho-z*.jpg`), del servicio WMTS PNOA-MA del [IGN / CNIG](https://pnoa.ign.es/web/portal/pnoa-imagen/visualizadores-y-servicios-web), [CC BY 4.0 scne.es](https://www.scne.es/). La regenera `scripts/build-demo-ortho.py`.
- **Modelo de terreno MDT05** (`crates/core/assets/demo-terrain.bin`), del servicio WCS INSPIRE del [IGN / CNIG](https://servicios.idee.es/wcs-inspire/mdt), [CC BY 4.0 scne.es](https://www.scne.es/). Lo regenera `scripts/build-demo-world.py`, que también planta los árboles (`demo-trees.csv`) donde la ortofoto enseña copas.
- **Cielo**: [Kloofendal 48d Partly Cloudy (Pure Sky)](https://polyhaven.com/a/kloofendal_48d_partly_cloudy_puresky) de Poly Haven, de Greg Zaal y Jarod Guest, [CC0](https://creativecommons.org/publicdomain/zero/1.0/). `ui/src/assets/sky.webp` es su mitad superior, girada para que el sol coincida con el del simulador.

## Vídeo y fotos de ejemplo

`field.mp4` es un montaje de fragmentos recortados, sin sonido, a 960 × 540 y 24 fps; las anotaciones las añade Cometa al reproducirlo. Las imágenes `frame-*.jpg` salen de él.

- 00–10 s · [Aerial views of a forest in Belarus](https://commons.wikimedia.org/wiki/File:Aerial_views_of_a_forest_in_Belarus.webm), Vladislav Sanikovich, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
- 10–20 s · [Bison Wallowing](https://commons.wikimedia.org/wiki/File:Bison_Wallowing_%2816435120353%29.webm), U.S. Fish and Wildlife Service, Midwest Region, dominio público.
- 20–24 s · [Hess Fire](https://commons.wikimedia.org/wiki/File:Hess_Fire.webm), BLM Alaska, Upper Yukon Zone, dominio público.
- 24–30 s · [Wildfires 101 · Day b roll](https://svs.gsfc.nasa.gov/14286/), NASA’s Goddard Space Flight Center.

`great-tit.jpg` es [Great tit](https://commons.wikimedia.org/wiki/File:20220713-great-tit.jpg), de Jethro Busby, [CC0](https://creativecommons.org/publicdomain/zero/1.0/). Los créditos no implican respaldo de los autores a Cometa.

## Modelos de Visión

Los instaladores no incluyen pesos: los descargas tú desde **Visión › Modelos**, desde Hugging Face o, para [dos conversiones ONNX](docs/model-exports.md), desde una publicación de GitHub. Cometa comprueba el tamaño y el SHA-256.

- [YOLO26n de flotek](https://huggingface.co/flotek/yolo26n-onnx) declara AGPL-3.0. Las demás variantes, de [onnx-community](https://huggingface.co/onnx-community/yolo26s-ONNX) (n FP32, s, m, l y x), no declaran licencia; son conversiones de Ultralytics YOLO26, que es AGPL-3.0.
- [MegaDetector V6 MIT](https://github.com/microsoft/MegaDetector) y [DroneMegaDetector RF-DETR](https://github.com/ConservationDronesAI/DroneMegaDetector) llevan sus [avisos de licencia](docs/model-notices.txt) en el paquete. El registro de [PyTorch Wildlife](https://zenodo.org/records/15398270) usa CC BY 4.0.
- [UWyo Wildlife](https://huggingface.co/UWyo/wildlife-north-american-wildlife) y [Wildfire Smoke](https://huggingface.co/kenantabak/yolo26s-wildfire-smoke-early-detection-tr) indican CC BY 4.0 en su ficha y AGPL-3.0 en los metadatos ONNX. Consulta a sus autores antes de redistribuirlos.
- [FireSmockDetect v6A](https://huggingface.co/TianchenGuan/FireSmockDetect-models) y [Thermal Fire](https://huggingface.co/lukasiktar11/thremal-fire-detector): AGPL-3.0.
- [Fire & Smoke](https://huggingface.co/DarshanM0di/fireandsmoke): metadatos contradictorios (el grafo dice AGPL-3.0 y el repositorio MIT). Revísalo antes de redistribuir.
- [ConvNeXt European Birds](https://huggingface.co/lakhaniabhi/convnext-tiny-european-birds) y [DeepForest ONNX](https://huggingface.co/lambdaz2404/aerial-tree-detection-and-counting-deepforest): MIT.
- [French Trees](https://huggingface.co/Maximaxou2/french-trees-vit-small): CC BY-NC 4.0.
