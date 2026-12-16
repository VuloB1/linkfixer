<p align="center">
  <img src="assets/icon-256.png" width="112" alt="Logo de LinkFixer: las letras V y K con un eslabón de cadena">
</p>

# LinkFixer

[![Versión](https://img.shields.io/github/v/release/VuloB1/linkfixer)](https://github.com/VuloB1/linkfixer/releases)
[![Licencia](https://img.shields.io/github/license/VuloB1/linkfixer)](LICENSE)

Copia el enlace de un post o un vídeo y LinkFixer lo convierte en el portapapeles para que Discord y Telegram lo reproduzcan directamente en el chat, sin abrir otra app.

Funciona en segundo plano desde la bandeja del sistema. Es gratis, de código abierto y no necesita cuenta.

## Qué convierte

| Red | Solo convierte | El enlace queda como |
| --- | --- | --- |
| X / Twitter | Posts con `/status/` | `vxtwitter.com` |
| Instagram | Reels y posts (`/reel/`, `/p/`) | `kkinstagram.com` |
| YouTube | Vídeos (`watch?v=`, `/shorts/`, `youtu.be/`) | Archivo de vídeo directo (`iv.igerman.cc`) |
| Bluesky | Posts (`/profile/…/post/…`) | `fxbsky.app` |
| TikTok | Vídeos y fotos (`/@user/video/…`), enlaces cortos `vm.`/`vt.` | `tiktokfix.com` (conserva el subdominio) |
| Facebook | Reels, `watch?v=`, vídeos de página y enlaces de compartir (`/share/…`) | `embeds.now/facebook.com/…` |
| Reddit | Posts (`/r/…/comments/…` y enlaces cortos `/r/…/s/…`) | `vxreddit.com` |

Los perfiles, la página principal y cualquier ruta que no sea una publicación quedan intactos. En YouTube se entrega el archivo en 360p (itag 18) y se limpian los parámetros de rastreo (`si`, `feature=share`); en el resto se conserva la ruta y la query originales.

## Instalación

Descarga `LinkFixer-Setup.exe` desde [Releases](https://github.com/VuloB1/linkfixer/releases) y ejecútalo. Se instala por usuario, sin pedir permisos de administrador, y deja un acceso en el menú Inicio. Durante la instalación puedes crear un acceso directo en el escritorio y activar el inicio con Windows; ambas cosas son opcionales.

Al abrirlo verás su ventana. Minimízala o ciérrala: la app se queda solo en la bandeja junto al reloj, sin botón en la barra de tareas, y sigue convirtiendo. Para salir del todo usa **Salir** en la ventana o en el menú de la bandeja.

## Uso

1. Copia cualquier enlace de la tabla.
2. Pégalo en Discord, Telegram o donde quieras compartirlo.

El enlace ya estará convertido. Detalles útiles:

- **Pausar**: botón de la ventana o el menú de la bandeja. Mientras está pausado no toca el portapapeles, y al reanudar no convierte lo copiado durante la pausa.
- **Iniciar con Windows**: interruptor en la ventana (también en el instalador). Solo entonces escribe una entrada en `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, y al desactivarlo la borra. Arranca oculto en la bandeja.
- **Estadísticas**: la ventana cuenta en memoria los enlaces convertidos de la sesión por red. No guarda ninguna lista ni escribe archivos.

## Actualizaciones automáticas

Al abrirse y cada 6 horas, LinkFixer consulta las releases públicas de este repo en GitHub. Si hay una versión más nueva, verás un aviso en la ventana y en el menú de la bandeja («Actualizar a vX.Y.Z»); la descarga solo empieza cuando lo aceptas, se verifica el hash SHA-256 publicado con la release y se instala en silencio, reabriendo la app ya actualizada. Desde la bandeja también puedes forzar una búsqueda con «Buscar actualizaciones…».

## Privacidad

- La aplicación no tiene cuenta ni telemetría y no escribe archivos. Su única conexión es buscar actualizaciones en GitHub (sin enviar ningún dato personal; la descarga solo ocurre si aceptas la actualización). La conversión de enlaces es 100 % local: solo lee y escribe el texto del portapapeles.
- Transparencia total en el sistema: no se inicia solo salvo que actives el interruptor, no instala servicios ni tareas programadas, y vive visible en la bandeja con su icono y su menú.
- Ten en cuenta que el enlace convertido apunta al servicio comunitario de cada red (tabla superior). Cuando Discord o Telegram lo previsualizan, son ellos quienes contactan con ese servicio para obtener el vídeo, igual que harían con el enlace original en X o Instagram.

## Problemas conocidos

- Los servicios de terceros pueden fallar de forma intermitente. Si una tarjeta sale con error, Discord guarda esa previsualización unos 30 minutos por URL: borra el mensaje y vuelve a pegar el enlace, o añade `&v=2` al final para forzar una consulta nueva.
- YouTube se comparte como archivo directo en 360p, el mismo flujo que sirven los fijadores habituales para poder reproducirlo en el chat.
- En la ventana no hay lista de enlaces convertidos, solo el último y las estadísticas de la sesión.

## Compilar desde el código fuente

Requisitos: Windows 10/11 x64, Rust con toolchain MSVC y las herramientas de C++ de Visual Studio Build Tools.

```powershell
cargo build --release   # deja el ejecutable en target\release\linkfixer.exe
cargo test              # 11 tests de las reglas de conversión
```

Con Inno Setup 6 puedes regenerar el instalador (opcional):

```powershell
& "C:\Users\Vulito\AppData\Local\Programs\Inno Setup 6\ISCC.exe" LinkFixer.iss
# resultado: target\installer\LinkFixer-Setup.exe
```

## Estructura del repo

- `src/main.rs`: toda la app. Conversión de enlaces, vigilante del portapapeles, bandeja del sistema, arranque con Windows e interfaz GPUI.
- `assets/`: logo en SVG (`icon.svg`, la fuente editable) y sus exportaciones PNG/ICO. `python assets\make_icon.py` las regenera con Pillow.
- `build.rs`: incrusta el icono y los datos de versión en el ejecutable.
- `LinkFixer.iss`: script del instalador de Inno Setup.

## Créditos y aviso

LinkFixer usa servicios comunitarios de terceros para que Discord y Telegram puedan reproducir el contenido: BetterTwitFix (`vxtwitter.com`), KKInstagram, el backend de Koutube (`iv.igerman.cc`), FxEmbed/FxBluesky, TikTokFix y embeds.now. La interfaz está hecha con [GPUI](https://github.com/zed-industries/gpui) (el framework de Zed) y el portapapeles con [arboard](https://github.com/1Password/arboard).

Proyecto independiente, sin afiliación con X, Instagram, YouTube, Bluesky, TikTok, Facebook, Discord ni con los servicios citados. Todos los nombres y marcas pertenecen a sus propietarios.

## Licencia

MIT. Consulta el archivo [LICENSE](LICENSE).