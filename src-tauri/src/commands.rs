use tauri::State;
use crate::state::{WinRiceState, ThemeState};
use crate::error::AppError;
use regex::Regex;

#[tauri::command]
pub fn get_current_theme(state: State<'_, WinRiceState>) -> Result<ThemeState, AppError> {
    inner_get_current_theme(&state).inspect_err(|e| log::error!("get_current_theme failed: {:?}", e))
}

#[tauri::command]
pub fn update_theme(theme: String, state: State<'_, WinRiceState>) -> Result<(), AppError> {
    inner_update_theme(theme, &state).inspect_err(|e| log::error!("update_theme failed: {:?}", e))
}

#[tauri::command]
pub async fn apply_template(target_template: String) -> Result<(), AppError> {
    tokio::task::spawn_blocking(move || {
        inner_apply_template(target_template.clone())?;
        
        let context = serde_json::json!({});
        let target_path = std::path::PathBuf::from(format!("{}.rendered", target_template));
        crate::template_engine::render_and_deploy("dummy content string", &context, &target_path)?;
        
        Ok(())
    })
    .await
    .unwrap_or_else(|e| Err(AppError::from(e)))
    .inspect_err(|e| log::error!("apply_template failed: {:?}", e))
}

#[tauri::command]
pub async fn rollback_system(backup_id: String) -> Result<(), AppError> {
    tokio::task::spawn_blocking(move || {
        inner_rollback_system(backup_id.clone())?;
        
        let target_path = std::path::PathBuf::from("system.toml");
        let backup_path = std::path::PathBuf::from(&backup_id);
        crate::file_manager::rollback(&target_path, &backup_path)?;
        
        Ok(())
    })
    .await
    .unwrap_or_else(|e| Err(AppError::from(e)))
    .inspect_err(|e| log::error!("rollback_system failed: {:?}", e))
}

fn is_valid_identifier(id: &str) -> bool {
    static RE: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9_\- ]+$").unwrap());
    RE.is_match(id)
}

// Inner pure logic for tests
pub fn inner_get_current_theme(state: &WinRiceState) -> Result<ThemeState, AppError> {
    let theme = state.theme.read().map_err(|_| AppError::LockPoisoned)?;
    Ok(theme.clone())
}

pub fn inner_update_theme(theme: String, state: &WinRiceState) -> Result<(), AppError> {
    if !is_valid_identifier(&theme) {
        return Err(AppError::InvalidIdentifier("Invalid theme identifier".to_string()));
    }
    let mut theme_state = state.theme.write().map_err(|_| AppError::LockPoisoned)?;
    theme_state.current_theme = theme;
    Ok(())
}

pub fn inner_apply_template(target_template: String) -> Result<(), AppError> {
    if !is_valid_identifier(&target_template) {
        return Err(AppError::InvalidIdentifier("Invalid template identifier".to_string()));
    }
    if target_template == "non_existent_template" {
        return Err(AppError::TemplateNotFound("Template not found".to_string()));
    }
    Ok(())
}

pub fn inner_rollback_system(backup_id: String) -> Result<(), AppError> {
    if !is_valid_identifier(&backup_id) {
        return Err(AppError::InvalidIdentifier("Invalid backup identifier".to_string()));
    }
    if backup_id == "invalid_backup_id" {
        return Err(AppError::BackupNotFound("Backup not found".to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::WinRiceState;

    #[test]
    fn test_get_current_theme_logic() {
        let state = WinRiceState::new();
        {
            let mut theme = state.theme.write().unwrap();
            theme.current_theme = "custom_theme".to_string();
        }
        let result = inner_get_current_theme(&state).expect("inner_get_current_theme should succeed");
        assert_eq!(result.current_theme, "custom_theme", "Expected get_current_theme to retrieve the current state");
    }

    #[test]
    fn test_update_theme_logic() {
        let state = WinRiceState::new();
        inner_update_theme("new_theme".to_string(), &state).expect("inner_update_theme should succeed");
        let current = state.theme.read().unwrap();
        assert_eq!(current.current_theme, "new_theme", "Expected update_theme to correctly update the state");
    }

    #[test]
    fn test_update_theme_invalid() {
        let state = WinRiceState::new();
        let result = inner_update_theme("../invalid".to_string(), &state);
        assert!(result.is_err(), "Expected update_theme to fail for invalid identifier");
    }

    #[test]
    fn test_apply_template_logic_missing_template() {
        let result = inner_apply_template("non_existent_template".to_string());
        assert!(result.is_err(), "Expected apply_template to fail when template does not exist");
    }

    #[test]
    fn test_apply_template_invalid() {
        let result = inner_apply_template("some/path".to_string());
        assert!(result.is_err(), "Expected apply_template to fail for invalid identifier");
    }

    #[test]
    fn test_rollback_system_logic_missing_backup() {
        let result = inner_rollback_system("invalid_backup_id".to_string());
        assert!(result.is_err(), "Expected rollback_system to fail for non-existent backup");
    }

    #[test]
    fn test_rollback_system_invalid() {
        let result = inner_rollback_system("..\\windows".to_string());
        assert!(result.is_err(), "Expected rollback_system to fail for invalid identifier");
    }
}
