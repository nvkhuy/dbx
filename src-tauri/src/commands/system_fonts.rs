#[tauri::command]
pub async fn list_system_fonts() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        #[cfg(feature = "system-fonts")]
        {
            let source = font_kit::source::SystemSource::new();
            let mut families = source.all_families().map_err(|err| err.to_string())?;
            families.sort();
            families.dedup();
            Ok(families)
        }
        #[cfg(not(feature = "system-fonts"))]
        {
            Ok(Vec::new())
        }
    })
    .await
    .map_err(|err| err.to_string())?
}
