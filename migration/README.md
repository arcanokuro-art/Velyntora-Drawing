# Migración de Velyntora Drawing a Rust + Flutter

Pruebas sin nombre ni número de versión público. Los metadatos internos exigidos por Android/Apple son independientes y no se muestran en el editor.

Esta carpeta es un **editor funcional en migración**, no una conversión completa ni un sustituto del producto oficial. El código Java/C++ anterior se conserva para comparar resultados y recuperar funciones pendientes. No se modifica main ni la publicación Reynosa.

## Arquitectura

- `native`: motor Rust independiente de Android; teselas dispersas de 64×64 con copy-on-write para historial. C ABI con propiedad explícita de memoria y handles validados.
- `flutter`: interfaz Dart/Flutter compartida; menús superiores, herramientas izquierda, capas derecha, lienzo central, paleta y estado inferiores.
- La vista previa mantiene una caché y recompone únicamente la región modificada por cada trazo.
- `flutter/lib/engine`: FFI ejecutada en un isolate dedicado. Se transfieren comandos y vistas limitadas a 1536 por lado, nunca imágenes 6000×6000 por cada evento del lápiz. La exportación sí procesa resolución completa.
- `scripts/build_native.py`: empaquetado del motor real para cada plataforma.

## Estado verificado

- [x] Crear lienzo hasta 6000×6000, pincel redondo con borde suavizado y presión, lápiz, borrador.
- [x] Cubeta contigua con tolerancia, cuentagotas, línea recta, rectángulo, elipse y degradado a transparente.
- [x] Capas, visibilidad, opacidad, duplicación, nombres, combinación con la inferior, orden y eliminación. Los 16 modos de mezcla se comparan con 1024 resultados del motor C++ original.
- [x] Deshacer/rehacer por transacción, cancelar trazos. Hasta 128 estados, con presupuesto adicional de historial de 128 MiB contabilizando teselas, índices y fuentes compartidas una sola vez. Se conservan los cambios más recientes; un único cambio grande puede superar ese presupuesto para permitir deshacerlo. El historial de curvas tiene un límite adicional de 32 MiB. Al superar el presupuesto, las instantáneas se comprimen en archivos temporales anónimos: hasta 256 MiB por documento, máximo configurable de 512 MiB. Se liberan al cerrar o descartar pasos. Si el almacenamiento falla o se llena, se conserva la política anterior de RAM y se avisa en el estado.
- [x] Lectura VLYCORE v1–v4, escritura compatible; metadatos originales de imagen/texto se preservan hasta editar/rasterizar esa capa.
- [x] Importar PNG, JPEG, WebP, BMP, TGA, ICO/CUR, GIF (primera imagen), TIFF, PNM (PBM/PGM/PPM), PCX, XBM/XPM, SVG vectorial estático, ANI (primer fotograma según secuencia), ICNS (PNG o RGB/RLE clásico con máscara) y QuickTime image (átomos idat, no vídeo) con límites de decodificación. El motor Rust conserva la fuente original como objeto editable y aplica orientación EXIF. Exportar PNG, JPEG (fondo blanco), WebP sin pérdida, BMP, TGA, TIFF, ICO hasta 256 px y PDF de una página a resolución completa. También GIF fijo con paleta de hasta 256 colores y alfa binario (umbral 128), y PPM P6 sobre blanco. PNM valida muestras y longitudes, acepta comentarios en cabecera y conserva el inicio binario exacto con LF/CRLF. Los lectores PCX/contenedores admiten hasta 64 MiB, XBM/XPM/SVG hasta 4 MiB; SVG admite hasta cuatro millones de píxeles, sin filtros, animaciones, imágenes incrustadas/externas ni DTD. Texto SVG usa fuentes del sistema con sustituciones disponibles. Contenedores anidados limitados a ocho niveles, ANI a 256 bloques.
- [x] Pruebas Rust de compatibilidad binaria, truncamiento, composición alfa, caché de regiones y undo; integración Flutter con el motor real y distribución de pantalla grande/estrecha. El workflow arranca el ejecutable Linux empaquetado y comprueba un trazo a través del FFI real.
- [x] Los 34 pinceles originales y sus nueve categorías, puntas, texturas, curvas de presión, flujo y mezcla. Comparación de píxeles contra el C++ anterior en las nueve categorías (tolerancia de redondeo de un nivel por canal).
- [x] Línea/curva editable: insertar y mover puntos, esquinas, suavizado, eliminar puntos interiores, confirmar/cancelar y recuperar geometría con deshacer. Fórmula de tangentes comparada con Java.
- [x] Selecciones rectangular/elíptica/lazo/varita; añadir, restar, intersecar e invertir; máscara exacta de pintura, mover píxeles/selección, portapapeles interno, tampón y recoloración. Figuras rellenas y giros/volteos de la capa activa.
- [ ] Validar estos controles y gestos en dispositivos físicos; las pruebas automatizadas no sustituyen esa revisión.
- [x] Texto editable con contenido UTF-8, color, familia, negrita/cursiva y ancho de ajuste. Insertar imágenes y volver a editar objetos; mover, redimensionar, girar, voltear y recortar desde la fuente original; vista previa local y confirmación como una transacción. Metadatos compatibles VLYCORE v3/v4 y rasterización explícita reversible.
- [ ] Validar tipografía y manejo de objetos en dispositivos físicos; se usan fuentes del sistema con sus sustituciones disponibles.
- [x] 39 efectos: los siete de píxeles y las 32 variantes adicionales originales (cuatro desenfoques, cinco distorsiones, siete artísticos/fotografía, cinco generadores, tres de objetos y ocho filtros auxiliares). Controles Flutter, selección y confirmación con una transacción. Las 32 variantes se comparan exactamente con 14.976 píxeles del C++ original en 128 casos con alfa parcial y máscaras; se conservan además las comparaciones anteriores de efectos/ajustes. Los desenfoques de caja y gaussiano limitan la memoria intermedia a filas. Los generadores conservan el límite original de cuatro millones de píxeles. Contorno/suavizado alfa requieren un mapa de distancias f32 del tamaño del lienzo; la admisión de memoria estima también esos mapas antes de ejecutar la operación.
- [x] Curvas de color: cinco canales (RGB, rojo, verde, azul y luminosidad), hasta 16 puntos por canal con interpolación lineal, edición gráfica y numérica. Los cinco mapas se validan antes de modificar píxeles y se confirman en una sola transacción; Cancelar no modifica el lienzo. Se aplica primero RGB, después cada color y al final luminosidad.
- [x] Abrir/exportar OpenRaster `.ora`: hasta 32 capas rasterizadas, orden, nombres UTF-8, opacidad, visibilidad, desplazamientos y capa activa. Los 16 modos conservan el mapeo original; XOR usa la extensión `velyntora:xor` y puede no ser compatible con otros programas. Archivo con `mimetype` primero y sin compresión, PNG de cada capa, imagen combinada y miniatura. Rechaza grupos, modos desconocidos, rutas duplicadas, DTD, XML >1 MiB y proyectos con memoria estimada de capas >256 MiB. No extrae rutas al sistema de archivos. ORA rasteriza objetos; `.vlycore` conserva texto y fuentes editables.
- [x] Impresión mediante el diálogo nativo con PDF compuesto en Rust: ajusta y centra el dibujo al papel y sus márgenes, conserva proporción y resolución. El controlador de impresora debe verificarse físicamente.
- [x] Tamaño de imagen multicapa con vecino cercano/bilineal premultiplicado; tamaño de lienzo con nueve anclajes y relleno transparente; recorte de todas las capas al contorno de selección. Medidas por píxeles/porcentaje, proporción bloqueable, máximo 6000 por lado y presupuesto conservador de 256 MiB por operación. Deshacer/rehacer restaura las dimensiones. Redimensionar imagen rasteriza los objetos; lienzo/recorte trasladan sus fuentes retenidas.
- [x] Recuperación automática cada 45 segundos y al pausar: dos generaciones con CRC32, escritura sincronizada y guardado en un hilo Rust desde una instantánea copy-on-write. Recupera capas, fuentes de texto/imagen y curvas sin confirmar; prueba la copia anterior si la reciente está dañada. Al arrancar pregunta si recuperar o descartar.
- [x] Eliminar con IA mediante MI-GAN local: máscara por trazos sobre la capa activa, intersección con la selección, SHA-256 del modelo, inferencia en hilo Rust con cancelación ONNX, vista previa antes de aplicar y un paso de Deshacer. Conserva el alfa y todos los píxeles exteriores. Para limitar memoria, procesa un recorte sin reescalar con contexto mínimo de 128 px (objetivo mínimo 512 px) y máximo de cuatro millones de píxeles; las zonas mayores se rechazan sin modificar el documento. Una sola tarea simultánea; la sesión se libera al terminar. El modelo y las licencias se incluyen en el instalador, sin descarga durante el uso.
- [x] Admisión global de memoria del motor por FFI: presupuesto estimado de 512 MiB en Android/iOS y 1024 MiB en escritorio. Cuenta documentos, historial y teselas compartidas una vez, portapapeles, máscaras, objetos, curvas y cachés; estima el espacio temporal de las operaciones y reserva capacidad mientras siguen activas IA/recuperación. Las operaciones que lo superan se rechazan antes de modificar el documento, con mensaje específico. Guardado VLYCORE transmitido directamente al búfer del cliente, sin duplicar el proyecto serializado en Rust. Es una estimación del motor: no limita las asignaciones de Flutter, los búferes del cliente FFI ni los controladores/bibliotecas externas, y requiere medir el pico real en dispositivos.
- [ ] Medir memoria total, lápiz y gestos en dispositivos físicos.
- [x] Pantalla de Inicio con imágenes originales, estructura compartida de escritorio/tableta y accesos a crear, abrir imagen/proyecto, continuar dibujo y ayuda. Volver a Inicio conserva el documento en memoria; crear/abrir otro confirma cambios pendientes. La recuperación se resuelve antes de habilitar Inicio.
- [x] Copias recientes locales: hasta ocho proyectos de 64 MiB sin comprimir y 128 MiB comprimidos en disco. Se guardan al abrir/guardar proyectos nativos; abrir una copia no depende de permisos sobre el archivo original. Quitar una copia no borra el original.
- [ ] Validación visual de Inicio en dispositivos físicos.
- [ ] Diseño nuevo para celulares: deliberadamente pospuesto por decisión del usuario.
- [ ] Validación funcional y rendimiento en equipos reales de las seis familias de dispositivos.

No sustituir documentos originales por archivos guardados desde esta prueba sin respaldo.

## Compilar

Requisitos: Flutter **3.50.3**, Rust estable, Python 3 y toolchain del sistema. `flutter pub get` instala las dependencias bloqueadas en `pubspec.lock`.

```sh
python3 migration/scripts/build_native.py linux
cd migration/flutter
flutter pub get
flutter build linux --release
```

En Windows, usar `windows` y `flutter build windows`. En macOS, `macos` construye Rust universal arm64/x86_64; copiar `flutter/native/libvelyntora_engine.dylib` a `APP/Contents/Frameworks` y firmar la aplicación resultante. Linux/Windows incorporan la biblioteca mediante CMake. Linux se compila sobre Ubuntu 22.04 (GLIBC 2.35) para admitir Ubuntu 22.04+ y Debian 12+; el empaquetador rechaza bibliotecas con requisitos GLIBC superiores.

Android: instalar SDK/NDK 28.2.13676358 y `cargo install cargo-ndk --locked`; ejecutar `build_native.py android`, luego `flutter build apk`. El identificador de prueba es `app.velyntora.drawing.migration`, separado de Reynosa, para evitar reemplazarla accidentalmente. El workflow usa la firma estable del repositorio y no expone claves.

iOS/iPadOS: requiere Mac y Xcode. Ejecutar `build_native.py ios` (dispositivo) o `ios-simulator`, luego `flutter build ios`. El archivo xcconfig generado enlaza estáticamente Rust y conserva explícitamente los símbolos FFI frente al descarte del enlazador. El simulador incluye Rust arm64 y x86_64 en un archivo universal; CI comprueba las definiciones FFI en las dos arquitecturas de los binarios empaquetados. El artefacto de simulador no se instala en iPhone/iPad físicos; distribución física requiere certificados/provisionamiento Apple.

## Comprobar

```sh
python3 migration/scripts/prepare_ai.py linux
VELYNTORA_MIGAN_MODEL="$PWD/migration/flutter/assets/remove_ai/migan_pipeline_v2.onnx" VELYNTORA_ORT="$PWD/migration/flutter/native/libonnxruntime.so" cargo test --locked --manifest-path migration/native/Cargo.toml
cargo build --release --locked --manifest-path migration/native/Cargo.toml
cd migration/flutter
flutter analyze
VELYNTORA_ENGINE=/ruta/absoluta/libvelyntora_engine.so flutter test
```

El workflow `Drawing Rust Flutter migration` compila Linux, Android, Windows, macOS y simulador iOS después de verificar. No publica en Google Play ni reemplaza los artefactos oficiales.

### Dependencias de IA

`prepare_ai.py` descarga en compilación el modelo oficial fijado por commit y SHA-256. ONNX Runtime 1.23.2 se fija por SHA-256 para Linux, Windows, macOS y Android; Apple móvil usa el XCFramework estático 1.23.2 extraído del paquete oficial firmado `Microsoft.ML.OnnxRuntime` de NuGet, con mínimo iOS/iPadOS 15.1. Se fijan SHA-256 del paquete completo y del archivo XCFramework; no se desactiva TLS ni se usa un espejo de terceros. Los binarios y el modelo no se guardan en git. La aplicación no requiere conexión para esta función. Las licencias MIT están incluidas como recursos `assets/remove_ai/`; el código Rust de integración usa el paquete `ort` (MIT/Apache-2.0).

### Selector de color, herramientas y recorte

El selector usa un plano de saturación/brillo y una banda de tono, con controles HSV, HEX y RGB sincronizados. Aplicar confirma el color; Cancelar conserva el anterior. Recientes (12) y favoritos (24) se guardan en `colors.json` en el directorio de soporte de la aplicación; si no se puede escribir, siguen disponibles durante la sesión.

Dibujar, Editar y Organizar se abren pulsando su encabezado. Las herramientas completas están en la lista desplazable, sin menú de tres puntos por sección. Dibujar contiene dos subsecciones independientes: Figuras sin relleno y Figuras con relleno. El grosor de contorno es independiente del tamaño del pincel. El botón de herramientas de la barra superior oculta/restaura todo el panel izquierdo sin afectar al panel Capas.

Recortar activa un marco propio: arrastrar para crearlo, arrastrar dentro para moverlo y usar sus ocho tiradores para ajustarlo. Aplicar recorte (o Intro) cambia las dimensiones de todas las capas en una única operación deshacer; Cancelar recorte (o Escape) deja el documento intacto. Los errores se muestran una sola vez, sin prefijos técnicos repetidos; se pueden cerrar y desaparecen tras seis segundos.

### Quitar fondo de imágenes — BiRefNet Lite normal (FP32)

Editar → Quitar fondo y Edición → Quitar fondo de imagen abren una vista previa de la capa seleccionada sobre transparencia. Quitar fondo genera una máscara suave; Ver original/Ver resultado permite comparar. Aplicar resultado modifica esa capa en un solo paso de Deshacer; Cancelar descarta la tarea y la vista previa. Las demás capas, la selección y las dimensiones permanecen intactas. Aplicar rasteriza objetos editables de la capa; Deshacer recupera también sus fuentes. Las capas inferiores se ven a través de las zonas transparentes. Exportar PNG/WebP conserva alfa, mientras JPEG utiliza fondo blanco.

Se distribuye el modelo ONNX FP32 normal, sin conversión FP16 ni cuantización: 224005088 bytes. Origen: https://huggingface.co/onnx-community/BiRefNet_lite-ONNX ; revisión de15b22ba131738a16dff04aab8bdf8dc32e3ac1, archivo onnx/model.onnx. SHA-256: 5600024376f572a557870a5eb0afb1e5961636bef4e1e22132025467d0f03333. El modelo original y la conversión declaran MIT; se incluye migration/licenses/BiRefNet-LICENSE.txt y se registra en los avisos de licencia de la app. La licencia original se obtuvo del commit 2713d1293ce8a923d5878f1f30177b78770bf24c de ZhengPeng7/BiRefNet.

prepare_ai.py descarga y verifica el modelo durante la compilación y lo divide en 27 recursos de hasta 8 MiB. El primer uso lo extrae con progreso a la carpeta de soporte; los siguientes reutilizan el archivo después de verificar su hash. Un archivo corrupto se reconstruye de los recursos incluidos. La app no descarga modelos ni envía imágenes a servidores.

Rust ejecuta ONNX Runtime CPU en un hilo de trabajo cancelable, con dos hilos internos sin espera activa. La entrada RGB se compone sobre blanco únicamente para inferencia, se redimensiona bilinealmente a 1024×1024 y normaliza con media [0.485,0.456,0.406] y desviación [0.229,0.224,0.225]. La salida recibe sigmoid y se interpola al tamaño original. Se multiplica el alfa existente y se conserva el RGB original de los píxeles visibles. No se reduce la resolución de la capa ni de exportación. La precisión de cabello, ilustraciones y fondos complejos depende del modelo; no se garantiza un recorte perfecto.

La versión normal requiere 64 bits. La prueba del modelo FP32 a 1024×1024 alcanzó aproximadamente 5.7 GiB de RSS en CPU. Se reserva un presupuesto de 6144 MiB más RGB/teselas de salida, con un máximo dedicado de 8 GiB. Los límites normales del editor permanecen iguales. Antes de extraer/cargar el modelo y de nuevo al iniciar se comprueba la memoria física disponible, con 512 MiB adicionales de margen: MemAvailable/cgroup en Linux y Android, GlobalMemoryStatusEx en Windows, páginas libres/inactivas de Mach en macOS y os_proc_available_memory en iOS. Si no hay margen suficiente, se muestra un aviso sin ejecutar inferencia. Los equipos de 4 GB no pueden ejecutar esta versión normal; incluso con 8 GB puede ser necesario cerrar otras aplicaciones. Este presupuesto no representa una medición exacta de todo el proceso/Flutter/controlador, y no garantiza que el sistema no termine la app por falta de memoria. No se ha medido el rendimiento en tabletas físicas. Cancelar también puede interrumpir ONNX Runtime y no confirma cambios.
