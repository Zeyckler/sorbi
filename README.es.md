# Sorbi

Una pequeña mascota de escritorio que te recuerda beber agua. Vive en una esquina de la pantalla, por encima de tus ventanas, se pone sedienta cuando no bebes a tu ritmo y se esconde entre vaso y vaso, así que solo aparece cuando toca beber.

**De dónde viene el nombre:** de *sorbito*, un sorbo pequeño, que es justo lo que Sorbi te pide: sorbitos a menudo.

[Read in English](README.md)

![Los seis compañeros](docs/buddies.png)

## Qué hace

- **Clic** en la mascota: apuntas un vaso. Se esconde con una pequeña animación y vuelve sola cuando toca el siguiente vaso, según tu horario y lo que llevas bebido. Si prefieres tenerla siempre a la vista, elige «Al beber: Se queda a la vista» en los ajustes: se queda y te avisa con su cara, un bocadillo y, si quieres, notificaciones.
- **Arrastrar**: la mueves; recuerda dónde la dejas, y el agua se mece al moverla.
- **Clic derecho**: beber (tu vaso habitual u otra cantidad), deshacer, pausar (`15 min`, `30 min`, `1 h` o hasta mañana), ajustes o salir.
- **Ratón encima**: ves lo que llevas y lo que te falta.
- **Icono en la bandeja del sistema**: un clic hace que la mascota aparezca. Su menú permite apuntar un vaso, pausar avisos (`1 h` o hasta mañana), abrir los ajustes o salir, y al pasar el ratón ves lo que llevas y cuándo vuelve.
- **Abrir la app otra vez** (por ejemplo desde el menú de aplicaciones): la mascota aparece con sus ajustes, aunque estuviera escondida. Sirve en escritorios sin bandeja.

En los ajustes (que se adaptan de 1 a 3 columnas según el ancho de la ventana) también puedes cambiar su tamaño (del 50 % al 200 %) y su opacidad (del 40 % al 100 %), bloquear su posición, poner a cero lo que llevas bebido hoy, tener un compañero distinto cada día, fijar un objetivo diario o tamaño de vaso propio, consultar la gráfica de los **Últimos 7 días** con tu racha, activar un sonido suave opcional de gota y el inicio automático con el sistema, pasar de modo claro a modo oscuro OLED con el botón del sol y la luna (sigue al sistema hasta que lo cambias), cambiar entre unidades métricas (`L, ml, kg`) o imperiales (`fl oz, lb`, detectadas automáticamente según tu región) y elegir el idioma. Sorbi habla español, inglés, chino, hindi, francés, bengalí, portugués, ruso, indonesio, alemán y japonés, y por defecto sigue el idioma del sistema (o inglés si no lo habla). El árabe y el urdu llegarán cuando la librería de la interfaz sepa escribir de derecha a izquierda. Las traducciones son bienvenidas: están en `locales/`.

**Crea tu propio compañero**: un paquete de compañero es una carpeta con imágenes PNG (una por estado de ánimo) y un pequeño `buddy.json`, e incluso puede traer agua simulada. Para añadirlo, arrastra su carpeta a la ventana de ajustes. La guía [docs/buddy-packs.md](docs/buddy-packs.md) (en inglés) explica cómo hacer uno a partir del ejemplo de [docs/example-pack](docs/example-pack/vaso).

Cada compañero enseña el progreso a su manera:

- **Sorbi** (la gota que da nombre a la app), **Michi** y **Guagua** se llenan de agua. Guagua menea la cola cuando cumples tu objetivo.
- **Planti** crece desde una semilla, hoja a hoja, hasta florecer.
- **Burbuja** se llena mientras un pez dorado nada dentro: descansa de vez en cuando, sube a tomar aire cuando vas con retraso y se lanza a por cada vaso que bebes.
- **Varadita**, la ballena, empieza varada en la arena. Al beber sube el mar sobre un fondo de conchas y algas, hasta que flota.

![Planti y Varadita del 0 al 100 %](docs/progress.png)

El agua está simulada: cada vaso cae dentro, hunde la superficie, salpica gotas que vuelven a caer y manda ondas de lado a lado, y el agua se balancea cuando la mascota salta o la arrastras. Todo está dibujado con vectores, así que se ve nítido a cualquier tamaño.

![La ventana de ajustes](docs/settings.png)

## Cuánta agua

Sin datos, el objetivo es beber 1,8 L al día: 1,6 L si indicas mujer y 2 L si indicas hombre. Sale de los valores de referencia de la Autoridad Europea de Seguridad Alimentaria (EFSA): 2 L de agua al día para las mujeres y 2,5 L para los hombres, contando la que llega con la comida, menos ese 20 % que aporta la comida.

Con tu peso (y, si quieres, tu edad):

- peso × ml por kg según la edad: 40 hasta los 30 años, 35 de 31 a 55 (o sin edad), 30 de 56 a 75 y 25 a partir de 76;
- ×0,9 para mujeres y ×0,95 si no indicas sexo;
- menos el 20 % que aporta la comida;
- siempre entre 1,2 L y 4,5 L.

Las cifras por kilo son una regla práctica muy usada en dietética: no hemos encontrado un estudio detrás de estos valores exactos, y la revisión de abajo explica de dónde salen fórmulas así. Tómalo como una estimación para adultos sanos, no como un consejo médico.

Fuentes (la app también las enlaza):

- Panel de la EFSA sobre productos dietéticos, nutrición y alergias (2010). *Scientific Opinion on Dietary Reference Values for water*. EFSA Journal 8(3):1459. https://doi.org/10.2903/j.efsa.2010.1459
- Institute of Medicine (2005). *Dietary Reference Intakes for Water, Potassium, Sodium, Chloride, and Sulfate*. The National Academies Press. https://doi.org/10.17226/10925
- Vivanti, A. (2012). *Origins for the estimations of water requirements in adults*. European Journal of Clinical Nutrition 66(12):1282–1289. https://pubmed.ncbi.nlm.nih.gov/23093341/

## Tu horario

Indica cuándo quieres que te acompañe (por ejemplo tu jornada, de 9:00 a 17:00 de lunes a viernes) y cuántas horas pasas despierto. En el horario te toca la parte proporcional: 8 de 16 horas despierto son la mitad del agua del día. El ritmo se reparte por igual a lo largo del horario: la mascota vuelve cuando ese ritmo alcanza lo que llevas más un vaso (nunca antes de 15 minutos, y a tiempo para el último vaso antes de que acabe el horario), te pide agua y, si quieres, también te avisa con una notificación del sistema. Fuera del horario no aparece.

## Instalar

En Linux, cuando esté publicada, desde tu tienda de aplicaciones: `sudo snap install sorbi` (Snap Store: el App Center de Ubuntu, Discover en Kubuntu) o `flatpak install flathub io.github.zeyckler.Sorbi` (Flathub: Discover, GNOME Software).

O descarga el archivo de tu sistema en la página de [Releases](../../releases):

- **Windows** (10 u 11, en PC Intel/AMD o ARM): `sorbi-…-windows-setup.exe`. Se instala solo para tu usuario, sin permisos de administrador, elige la versión adecuada para tu PC y puede abrir Sorbi al iniciar sesión. El instalador aún no está firmado, así que SmartScreen puede avisar de un editor desconocido: pulsa «Más información» y luego «Ejecutar de todas formas». También hay `.zip` portables para x64 y ARM64.
- **macOS** (11 o posterior, Apple Silicon o Intel): `sorbi-…-macos-universal.dmg`. Ábrelo y arrastra Sorbi a Aplicaciones. Apple aún no lo ha notarizado, así que la primera vez macOS se niega a abrirlo: ve a Ajustes del Sistema → Privacidad y seguridad y elige «Abrir igualmente».
- **Linux** (x86-64): el `.flatpak` sirve para cualquier distribución: ábrelo con Discover o GNOME Software, o ejecuta `flatpak install --user sorbi-…-linux-x86_64.flatpak`. En su entorno aislado, Sorbi tiene acceso a X11 (para quedarse encima de tus ventanas), a las notificaciones, a la bandeja, a la reproducción de audio (para el sonido suave opcional) y, solo para leer, a tu carpeta personal (para añadir los compañeros que arrastres). Si prefieres un paquete clásico: el `.deb` para Ubuntu, Kubuntu, Debian o Mint (`sudo apt install ./sorbi_…_amd64.deb`), el `.rpm` para Fedora u openSUSE (`sudo dnf install ./sorbi-….x86_64.rpm`), o el `.tar.gz` para cualquier otra: descomprímelo y ejecuta `./install.sh`, que lo instala para tu usuario en `~/.local`.

## Compilar

Necesitas Rust 1.95 o más reciente:

    cargo build --release

El ejecutable queda en `target/release/sorbi` (`sorbi.exe` en Windows). Solo puede haber una copia abierta a la vez.

### Instalar en KDE

    install -Dm755 target/release/sorbi ~/.local/bin/sorbi
    install -Dm644 assets/sorbi.desktop ~/.local/share/applications/sorbi.desktop
    install -Dm644 assets/sorbi.svg ~/.local/share/icons/hicolor/scalable/apps/sorbi.svg

`~/.local/bin` tiene que estar en tu `PATH`. Para que arranque al iniciar sesión: Preferencias del sistema → Arranque automático → Añadir aplicación → Sorbi.

## Plataformas

- **KDE Plasma** (probado en Plasma 6, Wayland): la app se abre a través de XWayland, que traen todos los escritorios Wayland, porque Wayland no deja que una app mantenga su ventana encima de las demás ni que elija dónde ponerla. En una sesión X11 funciona directamente, y si no hay ningún servidor X usa Wayland, como una ventana normal. La mascota no aparece en la barra de tareas ni en Alt+Tab; el icono usa la bandeja StatusNotifierItem del escritorio.
- **Otros escritorios Linux**: deberían funcionar igual. En GNOME, la bandeja necesita la extensión AppIndicator.
- **Windows**: funciona de forma nativa en Windows 10 y 11 (x64 y ARM64) usando DirectX 12 con DirectComposition para conseguir transparencia por píxel en GPUs dedicadas e integradas, físicas del agua en tiempo real al arrastrar la mascota e inicio automático nativo.
- **macOS**: compila, pero no se ha probado en un Mac. No tiene icono en el Dock: se maneja desde la mascota y su icono en la barra de menús.

La ventana de la mascota es un pequeño rectángulo transparente: mientras se ve, sus esquinas vacías no dejan hacer clic en lo que hay detrás.

## Tus datos

Todo se guarda en un único archivo, solo en tu equipo, y no se envía nada a ningún sitio:

- Linux: `~/.local/share/sorbi/state.json`
- macOS: `~/Library/Application Support/sorbi/state.json`
- Windows: `%APPDATA%\sorbi\state.json`

Los compañeros que añades se guardan en una carpeta `buddies` junto a ese archivo. El Flatpak guarda ambos en `~/.var/app/io.github.zeyckler.Sorbi/data/sorbi/`. Antes de llamarse Sorbi, la app era Water Companion: sus datos se mueven solos la primera vez que abres Sorbi.

## Consumo

La mascota solo se redibuja mientras algo se mueve (un parpadeo cada pocos segundos, un vaso, las olas). El resto del tiempo el proceso duerme: un 0,3 % de CPU y unos 45 MB en nuestras pruebas, y nada mientras está escondida. El pez dorado nada a ratos a 30 fotogramas por segundo y descansa entre medias, así que la pecera gasta algo más (menos de un 2 % en una sesión de prueba con renderizado por software).

## Colaborar

Los issues y pull requests son bienvenidos. Antes de enviar cambios, pasa `cargo fmt`, `cargo clippy --all-targets` y `cargo test`. [AGENTS.md](AGENTS.md) explica cómo está organizado el código y qué reglas sigue.

### Publicar una versión

1. Cambia la versión en `Cargo.toml`, añade una entrada `<release>` en `packaging/linux/flatpak/sorbi.metainfo.xml`, ejecuta `cargo build` para que `Cargo.lock` la siga y haz commit.
2. Etiqueta ese commit y sube la etiqueta: `git tag v0.2.0 && git push origin v0.2.0`.
3. El workflow Release compila el instalador de Windows (x64 y ARM64) y los `.zip` portables, el `.dmg` de macOS (Apple Silicon e Intel) y el `.flatpak`, los `.snap` (amd64 y arm64), el `.deb`, el `.rpm` y el `.tar.gz` de Linux, y los publica en una release de GitHub con sus sumas de comprobación. Si la etiqueta no coincide con `Cargo.toml` o falta la entrada `<release>` en `sorbi.metainfo.xml`, se detiene.

Firmar el instalador de Windows y notarizar la app de macOS requiere un certificado y una cuenta de Apple Developer; cuando los tengas, añádelos como secretos del repositorio y un paso de firma al workflow.

## Licencia

Sorbi se distribuye con la [licencia MIT](LICENSE-MIT) o la [Apache License 2.0](LICENSE-APACHE), a tu elección. Las fuentes Nunito y Noto Sans incluidas se distribuyen bajo la licencia SIL Open Font License (`assets/fonts/OFL.txt` y `assets/fonts/Noto-OFL.txt`).
