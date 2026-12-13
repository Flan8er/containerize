//! Containerize: a desktop app for Apple's `container` tool.

mod catalog;
mod jobs;
mod recreate;
mod settings;
mod store;
mod theme;
mod ui;
mod views;

use gpui::{
    App, AppContext, Bounds, Global, Menu, MenuItem, OsAction, QuitMode, SystemMenuType,
    TitlebarOptions, WindowBounds, WindowHandle, WindowOptions, point, px, size,
};
use gpui_platform::application;

use crate::settings::Settings;
use crate::store::Store;
use crate::theme::Theme;
use crate::ui::input;
use crate::views::Workspace;
use crate::views::workspace::*;

/// The main window, for menu actions to reach.
struct MainWindow(WindowHandle<Workspace>);

impl Global for MainWindow {}

fn with_workspace(
    cx: &mut App,
    f: impl FnOnce(&mut Workspace, &mut gpui::Window, &mut gpui::Context<Workspace>),
) {
    if let Some(window) = cx.try_global::<MainWindow>().map(|w| w.0) {
        window.update(cx, |ws, window, cx| f(ws, window, cx)).ok();
    }
}

fn set_menus(cx: &mut App) {
    cx.set_menus([
        Menu::new("Containerize").items([
            MenuItem::action("Settings…", ShowSettings),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Quit Containerize", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Container…", NewContainer),
            MenuItem::action("Pull Image…", PullImage),
            MenuItem::action("Build Image…", BuildImage),
            MenuItem::separator(),
            MenuItem::action("All Commands…", ShowCommands),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
            MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
            MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
            MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("View").items([
            MenuItem::action("Containers", ShowContainers),
            MenuItem::action("Images", ShowImages),
            MenuItem::action("Networks", ShowNetworks),
            MenuItem::action("Volumes", ShowVolumes),
            MenuItem::action("Image Builder", ShowBuilder),
            MenuItem::action("Registries", ShowRegistries),
            MenuItem::action("Machines", ShowMachines),
            MenuItem::action("System", ShowSystem),
            MenuItem::action("Activity", ShowActivity),
            MenuItem::separator(),
            MenuItem::action("Refresh", Refresh),
        ]),
        Menu::new("Services").items([
            MenuItem::action("Start Container Services", StartServices),
            MenuItem::action("Stop Container Services", StopServices),
            MenuItem::action("Restart Container Services", RestartServices),
        ]),
        Menu::new("Help").items([MenuItem::action("Container Documentation", OpenDocs)]),
    ]);
}

fn register_actions(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| with_workspace(cx, |ws, w, cx| ws.request_quit(w, cx)));
    cx.on_action(|_: &NewContainer, cx| with_workspace(cx, |ws, w, cx| ws.open_path(&["run"], &[], w, cx)));
    cx.on_action(|_: &PullImage, cx| {
        with_workspace(cx, |ws, w, cx| ws.open_path(&["image", "pull"], &[], w, cx))
    });
    cx.on_action(|_: &BuildImage, cx| with_workspace(cx, |ws, w, cx| ws.open_path(&["build"], &[], w, cx)));
    cx.on_action(|_: &Refresh, cx| {
        with_workspace(cx, |ws, _, cx| {
            ws.store.update(cx, |s, cx| s.refresh(&catalog::Kind::ALL, cx))
        })
    });
    cx.on_action(|_: &StartServices, cx| with_workspace(cx, |ws, w, cx| ws.start_services(w, cx)));
    cx.on_action(|_: &StopServices, cx| with_workspace(cx, |ws, w, cx| ws.stop_services(w, cx)));
    cx.on_action(|_: &RestartServices, cx| {
        with_workspace(cx, |ws, _, cx| ws.store.update(cx, |s, cx| s.restart_services(cx)))
    });
    cx.on_action(|_: &OpenDocs, cx| {
        cx.open_url("https://github.com/apple/container/blob/main/docs/command-reference.md")
    });

    macro_rules! page {
        ($($action:ident => $page:ident),* $(,)?) => {$(
            cx.on_action(|_: &$action, cx| with_workspace(cx, |ws, w, cx| ws.set_page(Page::$page, w, cx)));
        )*};
    }
    page!(
        ShowContainers => Containers,
        ShowImages => Images,
        ShowNetworks => Networks,
        ShowVolumes => Volumes,
        ShowBuilder => Builder,
        ShowRegistries => Registries,
        ShowMachines => Machines,
        ShowSystem => System,
        ShowActivity => Activity,
        ShowCommands => Commands,
        ShowSettings => Settings,
    );
}

/// Apps opened from Finder get a minimal `PATH` (`/usr/bin:/bin:/usr/sbin:/sbin`).
/// Add the usual install locations, so `container` and anything it runs are
/// found the same way as from Terminal.
fn extend_path() {
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let extra = ["/usr/local/bin", "/opt/homebrew/bin"]
        .into_iter()
        .map(std::path::PathBuf::from)
        .chain(home.map(|h| h.join(".local/bin")));
    for dir in extra {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    if let Ok(path) = std::env::join_paths(dirs) {
        // SAFETY: called first thing in `main`, before any other thread exists.
        unsafe { std::env::set_var("PATH", path) };
    }
}

fn main() {
    extend_path();
    application().with_quit_mode(QuitMode::Explicit).run(|cx: &mut App| {
        cx.set_global(Theme::light());
        input::bind_keys(cx);
        views::workspace::bind_keys(cx);
        register_actions(cx);
        set_menus(cx);

        let store = cx.new(|cx| Store::new(Settings::load(), cx));

        // If the app is quit some other way (logout, force quit from the Dock),
        // still ask the services to stop.
        let quitting = store.clone();
        cx.on_app_quit(move |cx| {
            quitting.update(cx, |s, _| s.stop_services_detached());
            async {}
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1240.), px(800.)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(720.), px(480.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Containerize".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(14.), px(14.))),
                }),
                ..Default::default()
            },
            {
                let store = store.clone();
                move |window, cx| {
                    cx.set_global(Theme::for_appearance(window.appearance()));
                    cx.new(|cx| Workspace::new(store, window, cx))
                }
            },
        );
        cx.spawn(async move |cx| match window.await {
            Ok(window) => cx.update(|cx| {
                cx.set_global(MainWindow(window));
                store.update(cx, |s, cx| s.boot(cx));
            }),
            Err(e) => {
                eprintln!("couldn't open the window: {e:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
}
