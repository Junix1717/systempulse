//! Comandos de la ventana (tarea 3.1).

use tauri::{Theme, WebviewWindow};

/// Tema de la barra de título nativa (D8): `"light"`, `"dark"` o `"system"`
/// (sigue a Windows).
///
/// Es un comando propio en lugar del permiso `core:window:allow-set-theme`
/// para no ampliar las capabilities: el frontend solo puede elegir entre tres
/// valores fijos.
///
/// # Errors
///
/// Si el valor no es uno de los tres o Windows rechaza el cambio.
#[tauri::command]
pub fn set_window_theme(window: WebviewWindow, theme: String) -> Result<(), String> {
    let theme = parse_theme(&theme)?;
    window.set_theme(theme).map_err(|err| {
        tracing::warn!(%err, "no se pudo cambiar el tema de la ventana");
        err.to_string()
    })
}

/// `None` = seguir el tema de Windows.
fn parse_theme(theme: &str) -> Result<Option<Theme>, String> {
    match theme {
        "light" => Ok(Some(Theme::Light)),
        "dark" => Ok(Some(Theme::Dark)),
        "system" => Ok(None),
        other => Err(format!("tema desconocido: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_three_modes() {
        assert_eq!(parse_theme("light"), Ok(Some(Theme::Light)));
        assert_eq!(parse_theme("dark"), Ok(Some(Theme::Dark)));
        assert_eq!(parse_theme("system"), Ok(None));
    }

    #[test]
    fn rejects_anything_else() {
        assert!(parse_theme("Dark").is_err());
        assert!(parse_theme("").is_err());
    }
}
