# YouTube Desktop

Aplicación de escritorio liviana para Windows desarrollada con **Tauri v2** (100% Rust en `src-tauri`, sin frameworks de frontend) para unificar **YouTube Music** y **YouTube** manteniendo la sesión de Google / YouTube Premium y reduciendo al mínimo el consumo de RAM.

## Características principales

- **Un único WebView activo a la vez:** Cambiá al instante dentro de la misma ventana entre **YouTube Music** (`https://music.youtube.com`) y **YouTube** (`https://www.youtube.com`). Cuando necesitás purgar memoria acumulada, `Ctrl+Shift+R` crea un WebView nuevo y destruye el anterior con `.destroy()` para liberar RAM de inmediato.
- **Compatibilidad total con Google / Premium / DRM:** Usa el User-Agent nativo y el directorio de datos por defecto de WebView2 para conservar el inicio de sesión, Widevine DRM, reproducción 1080p+, aceleración por hardware y controles multimedia nativos de Windows (SMTC).
- **Modo Picture-in-Picture (PiP) real sin cortar el video:**
  - Mantiene la ventana compacta (`480x270`, redimensionable y arrastrable) en `always_on_top` en la esquina inferior derecha del monitor actual.
  - En `youtube.com`, aísla el reproductor (`#movie_player` / `.html5-video-player`) con CSS inyectado respetando Trusted Types (sin `innerHTML`), conservando los controles nativos al pasar el mouse.
  - En `music.youtube.com`, funciona como mini-reproductor flotante.
- **Bandeja del sistema (System Tray) y reproducción en segundo plano:** Podés ocultar la ventana desde **Ventana -> Minimizar a la bandeja** o haciendo clic izquierdo sobre el ícono del tray para que la música siga sonando. Al cerrar con la `X` de la ventana, la aplicación se cierra por completo.
- **Volumen con la rueda del mouse (YouTube):** Al desplazar la rueda sobre el reproductor de video en YouTube, sube o baja el volumen en pasos de `1%` con indicador visual en pantalla.
- **Zoom al 90% por defecto:** Inicia al `90%` y habilita los atajos nativos de zoom (`Ctrl +`, `Ctrl -`, `Ctrl 0` y `Ctrl + rueda`), además de la opción *Zoom al 90% (Por defecto)* en el menú *Ventana*.
- **Abrir link desde el portapapeles:** Lee el portapapeles directamente desde Rust (`arboard`) y abre URLs válidas de `music.youtube.com`, `youtube.com` o `youtu.be` en el modo correspondiente.

## Atajos de teclado

| Atajo | Acción |
| --- | --- |
| `Ctrl+1` | Cambiar a **YouTube Music** |
| `Ctrl+2` | Cambiar a **YouTube** |
| `Alt+P` | Activar / desactivar **Picture-in-Picture (PiP)** |
| `F11` | Alternar pantalla completa |
| `Ctrl+Shift+V` | Abrir link de YouTube desde el portapapeles |
| `Ctrl+Shift+R` | **Liberar RAM / Recargar** (recrea el WebView actual) |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Ajustar zoom o restablecer al `100%` (menú *Ventana* vuelve a `90%`) |
| `Ctrl+Q` | Salir completamente de la aplicación |

## Requisitos

- **Windows 10 / 11** con **Microsoft Edge WebView2 Runtime** (incluido por defecto en Windows 11 y la mayoría de equipos con Windows 10).
- **Rust y Cargo** (`rustc` / `cargo` con toolchain `x86_64-pc-windows-msvc`).
- **Microsoft C++ Build Tools** (Visual Studio Build Tools con carga de trabajo *Desarrollo para el escritorio con C++*).
- **Tauri CLI v2**:
  ```powershell
  cargo install tauri-cli --version "^2.0.0" --locked
  ```

## Desarrollo y compilación

### Ejecutar en modo desarrollo

```powershell
cargo tauri dev
```

### Verificar compilación Rust sin warnings

```powershell
cargo check --manifest-path src-tauri/Cargo.toml
```

### Generar el instalador de Windows (`.msi` / `.exe`)

```powershell
cargo tauri build
```

Los instaladores generados quedarán en `src-tauri/target/release/bundle/`.
