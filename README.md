# SystemPulse

[![CI](https://github.com/Junix1717/systempulse/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Junix1717/systempulse/actions/workflows/ci.yml)
![Licencia: MIT OR Apache-2.0](https://img.shields.io/badge/licencia-MIT%20OR%20Apache--2.0-blue)
![Plataforma: Windows 11](https://img.shields.io/badge/plataforma-Windows%2011-0078D4)

Monitor de recursos del sistema para Windows 11: una alternativa moderna al Administrador de tareas, con monitoreo en tiempo real, historial local y, más adelante, alertas, detección de anomalías y diagnósticos.

> **Estado: en desarrollo temprano (Fase 2 de 7 terminada).** El motor de recopilación en Rust ya mide CPU, memoria, discos, red y procesos reales, pero la interfaz todavía no muestra métricas: eso llega en la Fase 3. Hoy la app abre su ventana, se comunica con el backend y escribe logs. El progreso por tareas está en [docs/ROADMAP.md](docs/ROADMAP.md).

## Objetivos

- **Ligera:** que el monitor no se convierta en un consumidor de recursos. Objetivo propuesto: backend < 1 % de CPU y < 40 MB de RAM a 1 Hz.
- **Métricas reales y verificables:** cada métrica se define en [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md) y se valida contra el Administrador de tareas.
- **Local y privada:** nada sale del equipo. Sin telemetría, sin cuentas, sin red.
- **Mínimo privilegio:** funciona como usuario estándar, sin drivers de kernel y sin pedir elevación.

## Funcionalidades

| Versión | Contenido | Estado |
| --- | --- | --- |
| v0.1 (MVP) | Overview, CPU, Memoria, Almacenamiento, Red, Procesos, Historial y Settings | 🔄 En desarrollo |
| v0.2 | Alertas y exportación CSV/JSON | ⏳ |
| v0.3 | GPU y modo bandeja | ⏳ |
| v0.4 | Detección de anomalías y diagnósticos | ⏳ |
| v1.0 | Optimización e instalador | ⏳ |

### Limitaciones conocidas

- **Temperatura de CPU no disponible.** Windows no la expone sin un driver de kernel, y SystemPulse no instala ninguno por seguridad. La app lo indicará explícitamente en lugar de mostrar un valor inventado ([ADR 0002](docs/adr/0002-sin-temperatura-cpu.md)).
- Algunos procesos del sistema niegan el acceso a un usuario estándar; de ellos se mostrarán solo los campos disponibles.
- Solo Windows 11.

## Stack

| Capa | Tecnología |
| --- | --- |
| Backend | Rust (edición 2024) |
| Escritorio | Tauri 2 (WebView2) |
| Frontend | Angular 22 + TypeScript (zoneless, signals) |
| Base de datos | SQLite (`rusqlite`), a partir de la Fase 4 |
| Gráficos | Apache ECharts, a partir de la Fase 3 |

La arquitectura (núcleo en Rust independiente de Tauri, comunicación por canales *push*, hilo de muestreo dedicado) está en [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Desarrollo

### Requisitos

- Windows 11.
- [Rust](https://rustup.rs/) stable con el toolchain MSVC, **1.95 o superior**. El repositorio fija el canal en `rust-toolchain.toml`.
- Visual Studio Build Tools con la carga de trabajo «Desarrollo para el escritorio con C++».
- WebView2 Runtime (viene con Windows 11).
- Node.js LTS (22.22.3+ o 24.15+).

Para comprobarlos todos:

```powershell
powershell -ExecutionPolicy Bypass -File docs\setup-check.ps1
```

### Comandos

```powershell
npm ci                    # dependencias del frontend (incluye la CLI de Tauri)
npm run tauri dev         # app en modo desarrollo, con recarga en caliente
npm run tauri build       # build de release con el frontend embebido
```

Checks de calidad (los mismos que ejecuta el CI en cada PR):

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
$env:RUSTDOCFLAGS='-D warnings'; cargo doc --workspace --no-deps
cargo test --workspace
cargo deny check          # requiere: cargo install cargo-deny --locked
npm run lint
npm run format:check
npm test
npm run build
```

La estrategia de pruebas, incluida la verificación en la ventana real, está en [docs/TESTING.md](docs/TESTING.md).

### Datos locales

| Qué | Dónde |
| --- | --- |
| Logs (uno por día, se conservan 14) | `%LOCALAPPDATA%\SystemPulse\logs` |
| Base de datos (desde la Fase 4) | `%LOCALAPPDATA%\SystemPulse\systempulse.db` |

El nivel de los logs se cambia con la variable de entorno `SYSTEMPULSE_LOG` (por ejemplo, `systempulse=trace`).

## Documentación

| Documento | Contenido |
| --- | --- |
| [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md) | Requisitos y definición de cada métrica |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Arquitectura implementada y planificada |
| [docs/ROADMAP.md](docs/ROADMAP.md) | Fases, tareas y progreso |
| [docs/DATABASE.md](docs/DATABASE.md) | Diseño del almacenamiento |
| [docs/TESTING.md](docs/TESTING.md) | Estrategia de pruebas y resultados |
| [docs/adr/](docs/adr/) | Registro de decisiones de arquitectura |
| [CHANGELOG.md](CHANGELOG.md) | Registro de cambios |

Los documentos de origen del proyecto son [docs/BRIEF.md](docs/BRIEF.md) (requisitos y metodología) y [docs/PHASE0.md](docs/PHASE0.md) (análisis técnico).

## Licencia

SystemPulse tiene **licencia dual**: puedes usarlo bajo cualquiera de estas dos licencias, a tu elección.

- Licencia MIT ([LICENSE-MIT](LICENSE-MIT))
- Licencia Apache, versión 2.0 ([LICENSE-APACHE](LICENSE-APACHE))

Es la convención habitual del ecosistema Rust. GitHub no reconoce automáticamente la licencia dual porque está repartida en dos archivos, pero es válida.

Los iconos de la interfaz son de [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) (Microsoft, MIT); su aviso de licencia está en [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Salvo que se indique lo contrario, cualquier contribución que envíes para su inclusión en el proyecto, tal como se define en la licencia Apache-2.0, se licenciará de forma dual como arriba, sin términos ni condiciones adicionales.
