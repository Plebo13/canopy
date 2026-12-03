//! Canopy backend: the Git layer, the repository list and the Tauri commands.

pub mod command_log;
pub mod commands;
pub mod git;
pub mod journal;
#[cfg(target_os = "macos")]
mod menu;
pub mod open;
pub mod paths;
pub mod prompts;
pub mod repos;
pub mod state;

use std::sync::Arc;

use tauri::Manager;

use command_log::EventObserver;
use git::ops::Ops;
use journal::FileJournal;

use git::GitCli;
use git::askpass::Askpass;
use git::flatpak::Flatpak;
use prompts::UiPrompter;
use repos::RepoList;
use state::AppState;

/// File name of the saved repository list, in the app data folder.
const REPO_LIST_FILE: &str = "repositories.json";

/// Folder of the mutation journal, in the app data folder.
const JOURNAL_DIR: &str = "journal";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    // Only macOS gets a menu bar: Cmd+W must close a tab, not the window.
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu::build).on_menu_event(menu::handle_event);
    builder
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            let file = app.path().app_data_dir()?.join(REPO_LIST_FILE);
            let repos = RepoList::load(file)?;
            // In a Flatpak, Git runs on the host (see `git::flatpak`).
            let flatpak = Flatpak::detect();
            let mut git = GitCli::default();
            if flatpak.is_some() {
                git = git.on_flatpak_host();
            }
            let git = git.with_observer(Arc::new(EventObserver::new(app.handle().clone())));
            let journal = Arc::new(FileJournal::new(
                app.path().app_data_dir()?.join(JOURNAL_DIR),
            ));
            // Git runs the Canopy executable as askpass (see `git::askpass`).
            let prompter = Arc::new(UiPrompter::new(app.handle().clone()));
            let mut ops = Ops::new(git.clone(), journal);
            let askpass = askpass(flatpak.as_ref(), prompter.clone());
            match askpass {
                Ok(askpass) => ops = ops.with_askpass(askpass),
                Err(err) => log::warn!("no askpass: {err}"),
            }
            app.manage(prompter);
            app.manage(AppState::new(git, ops, repos));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::config::effective_config,
            commands::git::git_info,
            commands::repos::list_repositories,
            commands::repos::add_repository,
            commands::repos::remove_repository,
            commands::repos::scan_for_repositories,
            commands::repos::cancel_scan,
            commands::repos::get_session,
            commands::repos::set_session,
            commands::history::log_open,
            commands::history::log_next,
            commands::history::log_close,
            commands::history::commit_details,
            commands::history::commit_file_diff,
            commands::history::tree_list,
            commands::history::file_at,
            commands::worktree::status,
            commands::worktree::worktree_diff,
            commands::worktree::stage_paths,
            commands::worktree::unstage_paths,
            commands::worktree::discard_paths,
            commands::worktree::apply_selection,
            commands::worktree::head_info,
            commands::worktree::commit,
            commands::worktree::cancel_operation,
            commands::branches::refs,
            commands::branches::ref_fingerprint,
            commands::branches::checkout_branch,
            commands::branches::checkout_remote_branch,
            commands::branches::checkout_detached,
            commands::branches::create_branch,
            commands::branches::rename_branch,
            commands::branches::delete_branch,
            commands::remote::fetch,
            commands::remote::pull,
            commands::remote::push,
            commands::remote::clone_repository,
            commands::remote::init_repository,
            commands::remote::answer_prompt,
            commands::operations::merge,
            commands::operations::cherry_pick,
            commands::operations::revert,
            commands::operations::abort_sequence,
            commands::operations::reset_preview,
            commands::operations::reset,
            commands::operations::stash_list,
            commands::operations::stash_push,
            commands::operations::stash_apply,
            commands::operations::stash_drop,
            commands::operations::worktrees,
            commands::operations::add_worktree,
            commands::operations::remove_worktree,
            commands::operations::prune_worktrees,
            commands::files::file_log_open,
            commands::files::file_log_next,
            commands::files::file_log_close,
            commands::files::blame,
            commands::files::conflict_file,
            commands::files::conflict_sides,
            commands::files::save_resolution,
            commands::files::resolve_side,
            commands::files::continue_sequence,
            commands::files::open_merge_tool,
            commands::open::open_in,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the Canopy application");
}

/// Builds the askpass for Git. In a Flatpak, Git on the host starts Canopy
/// through `flatpak run` (see [`Askpass::flatpak`]).
#[cfg(unix)]
fn askpass(flatpak: Option<&Flatpak>, prompter: Arc<UiPrompter>) -> std::io::Result<Askpass> {
    let exe = std::env::current_exe()?;
    match flatpak {
        Some(flatpak) => Askpass::flatpak(flatpak.shared_dir()?, flatpak.app_id()?, &exe, prompter),
        None => Ok(Askpass::new(exe, prompter)),
    }
}

/// Builds the askpass for Git. A Flatpak exists only on Linux, so other
/// platforms always use the normal askpass.
#[cfg(not(unix))]
fn askpass(_flatpak: Option<&Flatpak>, prompter: Arc<UiPrompter>) -> std::io::Result<Askpass> {
    Ok(Askpass::new(std::env::current_exe()?, prompter))
}
