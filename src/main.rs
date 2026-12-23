#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod catalog;
mod net;
mod shortcut;
mod store;
mod uninstall;
mod version;
mod winicon;

use catalog::App;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel, Weak};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

slint::include_modules!();

const VERSION: &str = env!("CARGO_PKG_VERSION");
const SELF_REPO: &str = "Kymoa/launcher";
const SELF_ASSET: &str = "Launcher.exe";

struct Shared {
    home: PathBuf,
    settings: store::Settings,
    apps: Vec<App>,
    /// id → dernière version publiée (si on a pu la lire)
    latest: HashMap<String, String>,
    /// id → version installée
    installed: HashMap<String, String>,
    busy: bool,
    /// Nombre de travaux lancés depuis l'ouverture (voir `refresh`)
    jobs: u64,
}

impl Shared {
    fn apps_dir(&self) -> PathBuf {
        store::apps_dir(&self.home, &self.settings)
    }

    fn exe(&self, app: &App) -> PathBuf {
        store::exe_path(&self.apps_dir(), app)
    }

    fn action(&self, app: &App) -> Action {
        decide(
            self.exe(app).exists(),
            self.installed.get(&app.id).map(String::as_str),
            self.latest.get(&app.id).map(String::as_str),
        )
    }
}

impl Shared {
    /// Retient la version `v` lue dans `exe`, sauf si l'appli a changé pendant la lecture
    /// (installation, désinstallation, autre dossier) : `before` est la version connue avant.
    fn record_version(
        &mut self,
        app: &App,
        exe: &std::path::Path,
        before: Option<&str>,
        v: String,
    ) -> bool {
        let known = self.installed.get(&app.id).map(String::as_str);
        if known != before || known == Some(v.as_str()) || self.exe(app) != exe {
            return false;
        }
        self.installed.insert(app.id.clone(), v);
        true
    }

    /// Enregistre `installed`. À appeler verrou tenu : deux fils n'écrivent jamais en même temps.
    fn save_installed(&self) -> Result<(), String> {
        store::save(&self.home, &self.installed)
    }
}

type State = Arc<Mutex<Shared>>;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Install = 0,
    Update = 1,
    Launch = 2,
}

/// Que proposer pour une appli ? Fonction pure.
fn decide(exe_exists: bool, installed: Option<&str>, latest: Option<&str>) -> Action {
    if !exe_exists {
        return Action::Install;
    }
    match (installed, latest) {
        (Some(i), Some(l)) if version::newer(l, i) => Action::Update,
        (None, Some(_)) => Action::Update, // présente mais version inconnue : on remet à niveau
        _ => Action::Launch,
    }
}

fn lock(s: &State) -> std::sync::MutexGuard<'_, Shared> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

fn trim_v(t: &str) -> &str {
    t.trim_start_matches('v')
}

thread_local! {
    /// Logos déjà décodés (clé : fichier, taille, date). Seul le fil de l interface y touche.
    static ICONS: std::cell::RefCell<HashMap<PathBuf, (u64, std::time::SystemTime, slint::Image)>> =
        std::cell::RefCell::new(HashMap::new());
}

/// Logo d une appli s il est téléchargé (à appeler depuis le fil de l interface).
fn load_icon(path: &std::path::Path) -> Option<slint::Image> {
    let meta = std::fs::metadata(path).ok()?;
    let key = (meta.len(), meta.modified().ok()?);
    ICONS.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((l, m, img)) = c.get(path) {
            if (*l, *m) == key {
                return Some(img.clone());
            }
        }
        let img = slint::Image::load_from_path(path).ok()?;
        c.insert(path.to_path_buf(), (key.0, key.1, img.clone()));
        Some(img)
    })
}

/// Lignes à afficher (à appeler depuis le fil de l'interface, à cause des logos).
fn build_rows(sh: &Shared) -> Vec<AppRow> {
    sh.apps
        .iter()
        .map(|a| {
            let inst = sh.installed.get(&a.id).map(String::as_str);
            let latest = sh.latest.get(&a.id).map(String::as_str);
            let action = sh.action(a);
            let exists = action != Action::Install;
            let installed = match (exists, inst) {
                (true, Some(i)) => i.to_string(),
                (true, None) => "inconnue".to_string(),
                (false, _) => "—".to_string(),
            };
            let state = match (action, latest) {
                (Action::Install, _) => "Pas installée",
                (Action::Update, _) => "Mise à jour disponible",
                (Action::Launch, Some(_)) => "À jour",
                (Action::Launch, None) => "Installée",
            };
            let from_app = store::read_accent(&sh.home, &a.id);
            let ((r, g, b), (tr, tg, tb)) = catalog::readable(catalog::pick_accent(
                exists,
                from_app.as_deref(),
                a.accent.as_deref(),
            ));
            let icon = load_icon(&store::icon_path(&sh.home, &a.id));
            AppRow {
                has_icon: icon.is_some(),
                icon: icon.unwrap_or_default(),
                id: a.id.as_str().into(),
                name: a.name.as_str().into(),
                description: a.description.as_str().into(),
                initial: a
                    .name
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_default()
                    .into(),
                accent: slint::Color::from_rgb_u8(r, g, b),
                on_accent: slint::Color::from_rgb_u8(tr, tg, tb),
                installed: installed.into(),
                latest: latest
                    .map(|l| trim_v(l).to_string())
                    .unwrap_or_else(|| "—".into())
                    .into(),
                action: action as i32,
                state: state.into(),
                can_shortcut: exists,
                data: if exists {
                    a.data_dirs()
                        .iter()
                        .map(|d| d.to_string_lossy())
                        .collect::<Vec<_>>()
                        .join(" et ")
                        .into()
                } else {
                    SharedString::default()
                },
            }
        })
        .collect()
}

/// Exécute `f` sur le fil de l'interface, si la fenêtre existe encore.
fn on_ui(ui: &Weak<MainWindow>, f: impl FnOnce(MainWindow) + Send + 'static) {
    let _ = ui.upgrade_in_event_loop(f);
}

fn push_rows(ui: &Weak<MainWindow>, st: &State) {
    let st = st.clone();
    on_ui(ui, move |w| {
        let rows = build_rows(&lock(&st));
        w.set_rows(ModelRc::new(VecModel::from(rows)));
    });
}

fn say(ui: &Weak<MainWindow>, text: impl Into<String>) {
    let text: SharedString = text.into().into();
    on_ui(ui, move |w| w.set_status(text));
}

/// Lance `job` dans un fil, un seul travail à la fois.
fn run_job(ui: &Weak<MainWindow>, st: &State, job: impl FnOnce() -> String + Send + 'static) {
    {
        let mut g = lock(st);
        if g.busy {
            return;
        }
        g.busy = true;
        g.jobs += 1;
    }
    on_ui(ui, |w| w.set_busy(true));
    let (ui, st) = (ui.clone(), st.clone());
    std::thread::spawn(move || {
        let msg = job();
        say(&ui, msg);
        push_rows(&ui, &st);
        lock(&st).busy = false;
        on_ui(&ui, |w| w.set_busy(false));
    });
}

/// Message de fin d'une vérification. Fonction pure.
fn check_message(has_update: bool, online: bool, ok: usize, total: usize) -> &'static str {
    if has_update {
        "Mises à jour disponibles."
    } else if ok == total {
        "Tout est à jour."
    } else if online || ok > 0 {
        "Certaines versions n'ont pas pu être vérifiées. Réessaie plus tard."
    } else {
        "Pas de connexion : tu peux lancer ce qui est déjà installé."
    }
}

/// Au démarrage : catalogue en ligne, dernières versions, version du launcher.
fn refresh(ui: Weak<MainWindow>, st: State, quiet: bool) {
    let jobs = lock(&st).jobs;
    if !quiet {
        say(&ui, "Vérification des mises à jour…");
    }
    std::thread::spawn(move || {
        let home = lock(&st).home.clone();
        let online = match catalog::fetch(&store::cache_path(&home)) {
            Ok(apps) => {
                lock(&st).apps = apps;
                true
            }
            Err(_) => false,
        };
        let apps = lock(&st).apps.clone();
        // Logos : téléchargés une fois, puis rafraîchis au bout d une semaine.
        let icon_jobs: Vec<_> = apps
            .iter()
            .filter_map(|a| {
                let url = a.icon.clone()?;
                let dest = store::icon_path(&home, &a.id);
                let frais = std::fs::metadata(&dest)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age < std::time::Duration::from_secs(7 * 24 * 3600));
                if frais {
                    return None;
                }
                Some(std::thread::spawn(move || net::download_icon(&url, &dest)))
            })
            .collect();
        let handles: Vec<_> = apps
            .into_iter()
            .map(|a| std::thread::spawn(move || (a.id.clone(), net::latest_tag(&a.repo))))
            .collect();
        let me = std::thread::spawn(|| net::latest_tag(SELF_REPO));
        let total = handles.len() + 1;
        let mut ok = 0;
        let mut has_update = false;
        for h in handles {
            if let Ok((id, Ok(tag))) = h.join() {
                lock(&st).latest.insert(id, tag);
                ok += 1;
            }
        }
        if let Ok(Ok(tag)) = me.join() {
            ok += 1;
            if version::newer(&tag, VERSION) {
                has_update = true;
                on_ui(&ui, move |w| w.set_self_update(tag.into()));
            }
        }
        for j in icon_jobs {
            let _ = j.join();
        }
        sync_installed_versions(&st);
        {
            let g = lock(&st);
            has_update |= g.apps.iter().any(|a| g.action(a) == Action::Update);
        }
        push_rows(&ui, &st);
        if !quiet {
            let msg = check_message(has_update, online, ok, total);
            // Un travail lancé entre-temps a son propre message : on ne l'écrase pas.
            on_ui(&ui, move |w| {
                if lock(&st).jobs == jobs {
                    w.set_status(msg.into());
                }
            });
        }
    });
}

/// Une appli peut s'être mise à jour seule : la version écrite dans son .exe fait foi.
fn sync_installed_versions(st: &State) {
    let todo: Vec<(App, PathBuf, Option<String>)> = {
        let g = lock(st);
        g.apps
            .iter()
            .map(|a| (a.clone(), g.exe(a), g.installed.get(&a.id).cloned()))
            .filter(|(_, p, _)| p.exists())
            .collect()
    };
    for (app, exe, before) in todo {
        if let Some(v) = net::exe_version(&exe) {
            let mut g = lock(st);
            if g.record_version(&app, &exe, before.as_deref(), v) {
                let _ = g.save_installed();
            }
        }
    }
}

fn find(st: &State, id: &str) -> Option<(App, PathBuf, Action, Option<String>)> {
    let g = lock(st);
    let a = g.apps.iter().find(|a| a.id == id)?.clone();
    let (exe, action) = (g.exe(&a), g.action(&a));
    let latest = g.latest.get(&a.id).cloned();
    Some((a, exe, action, latest))
}

fn on_primary(ui: &Weak<MainWindow>, st: &State, id: String) {
    let Some((app, exe, action, latest)) = find(st, &id) else {
        return;
    };
    let (st2, ui3) = (st.clone(), ui.clone());
    run_job(ui, st, move || match action {
        Action::Launch => {
            let mut cmd = std::process::Command::new(&exe);
            if let Some(d) = exe.parent() {
                cmd.current_dir(d);
            }
            match cmd.spawn() {
                Ok(_) => {
                    after_launch(&ui3, &st2);
                    format!("{} est lancé.", app.name)
                }
                Err(e) => format!("Impossible de lancer {} : {e}", app.name),
            }
        }
        Action::Install | Action::Update => {
            let verbe = if action == Action::Install {
                "Installation"
            } else {
                "Mise à jour"
            };
            let tag = match latest.map(Ok).unwrap_or_else(|| net::latest_tag(&app.repo)) {
                Ok(t) => t,
                Err(e) => return e,
            };
            match net::install_exe(&exe, &app.name, &app.repo, &app.asset, &tag, true) {
                Ok(()) => {
                    let saved = {
                        let mut g = lock(&st2);
                        g.latest.insert(app.id.clone(), tag.clone());
                        g.installed.insert(app.id.clone(), trim_v(&tag).to_string());
                        g.save_installed()
                    };
                    match saved {
                        Ok(()) => format!("{} terminée : {} {}.", verbe, app.name, trim_v(&tag)),
                        Err(e) => format!("{} faite, mais {e}", verbe),
                    }
                }
                Err(e) => e,
            }
        }
    });
    // Pendant le travail, l'état affiché reste celui d'avant ; le message arrive à la fin.
    say(ui, "Un instant…");
}

fn show_apps_dir(ui: &Weak<MainWindow>, st: &State) {
    let text: SharedString = lock(st).apps_dir().to_string_lossy().into_owned().into();
    on_ui(ui, move |w| w.set_apps_dir(text));
}

/// Change le dossier d'installation (`None` = dossier par défaut) et l'enregistre.
fn apply_apps_dir(st: &State, dir: Option<PathBuf>) -> String {
    if let Some(d) = &dir {
        if let Err(e) = std::fs::create_dir_all(d) {
            return format!("Dossier inutilisable : {e}");
        }
        let probe = d.join(".launcher-test");
        if let Err(e) = std::fs::write(&probe, b"") {
            return format!("Impossible d'écrire dans ce dossier : {e}");
        }
        let _ = std::fs::remove_file(probe);
    }
    let (home, settings) = {
        let mut g = lock(st);
        g.settings.apps_dir = dir.map(|d| d.to_string_lossy().into_owned());
        (g.home.clone(), g.settings.clone())
    };
    sync_installed_versions(st);
    match store::save_settings(&home, &settings) {
        Ok(()) => format!(
            "Les applications s'installeront dans : {}",
            store::apps_dir(&home, &settings).display()
        ),
        Err(e) => e,
    }
}

fn on_choose_folder(ui: &Weak<MainWindow>, st: &State) {
    let start = lock(st).apps_dir();
    let (ui2, st2) = (ui.clone(), st.clone());
    run_job(ui, st, move || {
        let msg = match net::pick_folder(&start) {
            None => "Aucun changement.".to_string(),
            Some(p) => apply_apps_dir(&st2, Some(p)),
        };
        show_apps_dir(&ui2, &st2);
        msg
    });
}

fn on_reset_folder(ui: &Weak<MainWindow>, st: &State) {
    let (ui2, st2) = (ui.clone(), st.clone());
    run_job(ui, st, move || {
        let msg = apply_apps_dir(&st2, None);
        show_apps_dir(&ui2, &st2);
        msg
    });
}

/// Ce que le launcher fait une fois une appli lancée (réglage « Après Lancer »).
fn after_launch(ui: &Weak<MainWindow>, st: &State) {
    let mode = lock(st).settings.after_launch.clone();
    let (ui, st) = (ui.clone(), st.clone());
    let _ = slint::invoke_from_event_loop(move || match mode.as_str() {
        "minimize" => {
            if let Some(w) = ui.upgrade() {
                w.window().set_minimized(true);
            }
        }
        "close" => {
            save_window(&ui, &st);
            let _ = slint::quit_event_loop();
        }
        _ => {}
    });
}

/// Retient la taille et la position de la fenêtre (si le réglage est actif et qu elle est en mode normal).
fn save_window(ui: &Weak<MainWindow>, st: &State) {
    let Some(w) = ui.upgrade() else { return };
    let win = w.window();
    let (home, settings) = {
        let mut g = lock(st);
        if !g.settings.remember_window
            || win.is_fullscreen()
            || win.is_maximized()
            || win.is_minimized()
        {
            return;
        }
        let (size, pos) = (win.size(), win.position());
        if size.width < 300 || size.height < 300 || pos.x < -10000 || pos.y < -10000 {
            return;
        }
        g.settings.window = Some(store::WindowState {
            w: size.width,
            h: size.height,
            x: pos.x,
            y: pos.y,
        });
        (g.home.clone(), g.settings.clone())
    };
    let _ = store::save_settings(&home, &settings);
}

/// Remet la fenêtre où elle était (si cet endroit existe encore à l écran).
fn restore_window(ui: &MainWindow, s: &store::Settings) {
    if s.start_fullscreen {
        ui.window().set_fullscreen(true);
        return;
    }
    let Some(ws) = s.window.filter(|_| s.remember_window) else {
        return;
    };
    let (vx, vy, vw, vh) = winicon::virtual_screen();
    let visible =
        ws.x + 100 > vx && ws.x < vx + vw - 100 && ws.y >= vy - 10 && ws.y < vy + vh - 100;
    ui.window().set_size(slint::PhysicalSize::new(ws.w, ws.h));
    if visible {
        ui.window()
            .set_position(slint::PhysicalPosition::new(ws.x, ws.y));
    }
}

/// Affiche les réglages dans l interface.
fn show_settings(ui: &MainWindow, s: &store::Settings) {
    ui.set_ui_scale(s.ui_scale.as_str().into());
    ui.set_start_fullscreen(s.start_fullscreen);
    ui.set_remember_window(s.remember_window);
    ui.set_after_launch(s.after_launch.as_str().into());
    ui.set_reduce_motion(s.reduce_motion);
}

fn on_option(ui: &Weak<MainWindow>, st: &State, key: &str, value: &str) {
    let (home, settings) = {
        let mut g = lock(st);
        let on = value == "1";
        match key {
            "ui_scale" if ["auto", "100", "125", "150"].contains(&value) => {
                g.settings.ui_scale = value.into();
            }
            "after_launch" if ["keep", "minimize", "close"].contains(&value) => {
                g.settings.after_launch = value.into();
            }
            "start_fullscreen" => g.settings.start_fullscreen = on,
            "remember_window" => {
                g.settings.remember_window = on;
                if !on {
                    g.settings.window = None;
                }
            }
            "reduce_motion" => g.settings.reduce_motion = on,
            _ => return,
        }
        (g.home.clone(), g.settings.clone())
    };
    if let Err(e) = store::save_settings(&home, &settings) {
        say(ui, e);
    }
}

fn on_reset_settings(ui: &Weak<MainWindow>, st: &State) {
    let (home, settings) = {
        let mut g = lock(st);
        // Le dossier d'installation est gardé : sinon les applis paraîtraient désinstallées.
        g.settings = store::Settings {
            apps_dir: g.settings.apps_dir.take(),
            ..Default::default()
        };
        (g.home.clone(), g.settings.clone())
    };
    let msg = match store::save_settings(&home, &settings) {
        Ok(()) => "Réglages remis à zéro.".to_string(),
        Err(e) => e,
    };
    on_ui(ui, move |w| {
        show_settings(&w, &settings);
        w.window().set_fullscreen(false);
    });
    say(ui, msg);
}

fn on_uninstall(ui: &Weak<MainWindow>, st: &State, id: String, with_data: bool) {
    let Some((app, exe, _, _)) = find(st, &id) else {
        return;
    };
    let st2 = st.clone();
    run_job(ui, st, move || {
        let data = app.data_dirs();
        let to_remove: &[PathBuf] = if with_data { &data } else { &[] };
        let patience = std::time::Duration::from_secs(5);
        if let Err(e) = uninstall::uninstall(&exe, &app.name, to_remove, patience) {
            return e;
        }
        let saved = {
            let mut g = lock(&st2);
            g.installed.remove(&app.id);
            g.save_installed()
        };
        let mut msg = format!("{} désinstallée.", app.name);
        if !data.is_empty() {
            msg.push_str(if with_data {
                " Tes données ont été supprimées."
            } else {
                " Tes données sont conservées."
            });
        }
        if let Err(e) = saved {
            msg = format!("{msg} ({e})");
        }
        msg
    });
}

fn clean_filename(s: &str) -> String {
    s.chars()
        .map(|c| {
            if r#"<>:"/\|?*"#.contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect()
}

fn on_shortcut(ui: &Weak<MainWindow>, st: &State, id: String) {
    let Some((app, exe, _, _)) = find(st, &id) else {
        return;
    };
    run_job(ui, st, move || {
        let dir = match shortcut::desktop() {
            Ok(d) => d,
            Err(e) => return e,
        };
        match shortcut::create(&dir, &clean_filename(&app.name), &exe) {
            Ok(true) => format!("Raccourci « {} » ajouté sur le Bureau.", app.name),
            Ok(false) => format!(
                "Un raccourci « {} » existe déjà sur le Bureau : je n'y touche pas.",
                app.name
            ),
            Err(e) => e,
        }
    });
}

fn on_update_self(ui: &Weak<MainWindow>, st: &State, tag: String) {
    let ui2 = ui.clone();
    run_job(ui, st, move || {
        let exe = match std::env::current_exe() {
            Ok(e) => e,
            Err(e) => return format!("Programme introuvable : {e}"),
        };
        say(&ui2, "Téléchargement du nouveau launcher…");
        match net::install_exe(&exe, "Le launcher", SELF_REPO, SELF_ASSET, &tag, false) {
            Ok(()) => match std::process::Command::new(&exe).spawn() {
                Ok(_) => {
                    let _ = slint::invoke_from_event_loop(|| {
                        let _ = slint::quit_event_loop();
                    });
                    "Launcher mis à jour, redémarrage…".to_string()
                }
                // On reste ouvert : sinon la fenêtre disparaîtrait sans explication
                Err(e) => format!(
                    "Launcher mis à jour, mais Windows n'a pas pu l'ouvrir : ferme-le et rouvre-le. ({e})"
                ),
            },
            Err(e) => e,
        }
    });
}

fn main() -> Result<(), slint::PlatformError> {
    if let Ok(exe) = std::env::current_exe() {
        net::cleanup_old(&exe);
    }
    let home = store::home();
    let apps = catalog::offline(&store::cache_path(&home));
    let settings = store::load_settings(&home);
    store::migrate_nested(&store::apps_dir(&home, &settings), &apps);
    let st: State = Arc::new(Mutex::new(Shared {
        installed: store::load(&home),
        settings,
        home,
        apps,
        latest: HashMap::new(),
        busy: false,
        jobs: 0,
    }));

    let ui = MainWindow::new()?;
    ui.set_launcher_version(VERSION.into());
    let weak = ui.as_weak();
    push_rows(&weak, &st);

    ui.on_primary({
        let (w, s) = (weak.clone(), st.clone());
        move |id| on_primary(&w, &s, id.to_string())
    });
    ui.on_shortcut({
        let (w, s) = (weak.clone(), st.clone());
        move |id| on_shortcut(&w, &s, id.to_string())
    });
    ui.on_check_updates({
        let (w, s) = (weak.clone(), st.clone());
        move || {
            if !lock(&s).busy {
                refresh(w.clone(), s.clone(), false);
            }
        }
    });
    ui.on_choose_folder({
        let (w, s) = (weak.clone(), st.clone());
        move || on_choose_folder(&w, &s)
    });
    ui.on_reset_folder({
        let (w, s) = (weak.clone(), st.clone());
        move || on_reset_folder(&w, &s)
    });
    show_apps_dir(&weak, &st);
    {
        let settings = lock(&st).settings.clone();
        show_settings(&ui, &settings);
        restore_window(&ui, &settings);
    }
    ui.on_option({
        let (w, s) = (weak.clone(), st.clone());
        move |k, v| on_option(&w, &s, &k, &v)
    });
    ui.on_uninstall({
        let (w, s) = (weak.clone(), st.clone());
        move |id, with_data| on_uninstall(&w, &s, id.to_string(), with_data)
    });
    ui.on_reset_settings({
        let (w, s) = (weak.clone(), st.clone());
        move || on_reset_settings(&w, &s)
    });
    ui.window().on_close_requested({
        let (w, s) = (weak.clone(), st.clone());
        move || {
            save_window(&w, &s);
            slint::CloseRequestResponse::HideWindow
        }
    });
    ui.on_update_self({
        let (w, s) = (weak.clone(), st.clone());
        move || {
            if let Some(ui) = w.upgrade() {
                on_update_self(&w, &s, ui.get_self_update().to_string());
            }
        }
    });

    // Une appli peut changer de couleur pendant que le launcher est ouvert : on relit toutes les 2 s.
    let timer = slint::Timer::default();
    {
        let (w, s) = (weak.clone(), st.clone());
        let mut last: Vec<(SharedString, slint::Color)> = Vec::new();
        timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_secs(2),
            move || {
                let rows = build_rows(&lock(&s));
                let sig: Vec<_> = rows.iter().map(|r| (r.id.clone(), r.accent)).collect();
                if sig != last {
                    last = sig;
                    if let Some(ui) = w.upgrade() {
                        ui.set_rows(ModelRc::new(VecModel::from(rows)));
                    }
                }
            },
        );
    }

    // Le launcher reste parfois ouvert longtemps : on revérifie les versions toutes les 5 min.
    let recheck = slint::Timer::default();
    {
        let (w, s) = (weak.clone(), st.clone());
        recheck.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_secs(300),
            move || {
                if !lock(&s).busy {
                    refresh(w.clone(), s.clone(), true);
                }
            },
        );
    }

    // Icône de la barre des tâches, une fois la fenêtre ouverte
    let icon_timer = slint::Timer::default();
    icon_timer.start(
        slint::TimerMode::SingleShot,
        std::time::Duration::from_millis(400),
        winicon::apply,
    );

    refresh(weak, st, false);
    ui.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choix_du_bouton() {
        assert_eq!(decide(false, None, Some("v1.0.0")), Action::Install);
        assert_eq!(decide(false, Some("1.0.0"), None), Action::Install);
        assert_eq!(
            decide(true, Some("0.15.0"), Some("v0.16.0")),
            Action::Update
        );
        assert_eq!(
            decide(true, Some("0.16.0"), Some("v0.16.0")),
            Action::Launch
        );
        assert_eq!(decide(true, Some("0.16.0"), None), Action::Launch); // hors ligne
        assert_eq!(decide(true, None, Some("v0.16.0")), Action::Update);
        assert_eq!(decide(true, None, None), Action::Launch);
    }

    /// Installation réelle (réseau) de Spodeeze dans un dossier temporaire, puis lancement de 4 s.
    /// Les données de l'appli (APPDATA) sont aussi redirigées vers le dossier temporaire.
    #[test]
    #[ignore]
    fn installe_et_lance_spodeeze() {
        let d = std::env::temp_dir().join(format!("launcher-reel-{}", std::process::id()));
        let app = catalog::embedded().remove(0);
        let exe = store::exe_path(&d, &app);
        let tag = net::latest_tag(&app.repo).unwrap();
        net::install_exe(&exe, &app.name, &app.repo, &app.asset, &tag, true).unwrap();
        let mut m = HashMap::new();
        m.insert(app.id.clone(), trim_v(&tag).to_string());
        store::save(&d, &m).unwrap();
        assert_eq!(store::load(&d), m);
        let mut child = std::process::Command::new(&exe)
            .current_dir(exe.parent().unwrap())
            .env("APPDATA", d.join("roaming"))
            .env("LOCALAPPDATA", d.join("local"))
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_secs(4));
        let vivant = child.try_wait().unwrap().is_none();
        let occupe = net::is_running(&exe);
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&d);
        assert!(vivant, "Spodeeze s'est arrêté tout de suite");
        assert!(occupe);
    }

    #[test]
    fn message_de_verification() {
        assert_eq!(check_message(false, true, 3, 3), "Tout est à jour.");
        assert_eq!(check_message(true, true, 1, 3), "Mises à jour disponibles.");
        for (online, ok) in [(true, 0), (true, 2), (false, 1)] {
            let m = check_message(false, online, ok, 3);
            assert!(m.starts_with("Certaines versions"), "{m}");
        }
        assert!(check_message(false, false, 0, 3).starts_with("Pas de connexion"));
    }

    #[test]
    fn version_lue_pendant_une_installation() {
        let app = catalog::embedded().remove(0);
        let mut sh = Shared {
            home: PathBuf::from("C:\\essai"),
            settings: store::Settings::default(),
            apps: vec![app.clone()],
            latest: HashMap::new(),
            installed: HashMap::from([(app.id.clone(), "0.17.0".to_string())]),
            busy: false,
            jobs: 0,
        };
        let exe = sh.exe(&app);
        // l'appli s'est mise à jour seule : on retient
        assert!(sh.record_version(&app, &exe, Some("0.17.0"), "0.17.1".into()));
        // une installation a fini pendant la lecture : l'ancienne version est ignorée
        sh.installed.insert(app.id.clone(), "0.18.0".into());
        assert!(!sh.record_version(&app, &exe, Some("0.17.1"), "0.17.1".into()));
        // désinstallée, ou dossier changé, pendant la lecture
        assert!(!sh.record_version(
            &app,
            std::path::Path::new("D:\\x.exe"),
            Some("0.18.0"),
            "0.1.0".into()
        ));
        assert_eq!(sh.installed[&app.id], "0.18.0");
        sh.installed.clear();
        assert!(!sh.record_version(&app, &exe, Some("0.18.0"), "0.18.0".into()));
        assert!(sh.installed.is_empty());
    }

    #[test]
    fn noms_de_fichier() {
        assert_eq!(clean_filename("A/B:c"), "A_B_c");
        assert_eq!(clean_filename("Spodeeze"), "Spodeeze");
    }
}

#[cfg(test)]
mod tests_dossier {
    use super::*;

    #[test]
    fn changement_de_dossier() {
        let d = std::env::temp_dir().join(format!("launcher-dir-{}", std::process::id()));
        let st: State = Arc::new(Mutex::new(Shared {
            home: d.join("home"),
            settings: store::Settings::default(),
            apps: catalog::embedded(),
            latest: HashMap::new(),
            installed: HashMap::new(),
            busy: false,
            jobs: 0,
        }));
        let choisi = d.join("mes jeux");
        let msg = apply_apps_dir(&st, Some(choisi.clone()));
        assert!(
            msg.starts_with("Les applications s'installeront dans"),
            "{msg}"
        );
        assert!(choisi.is_dir());
        assert!(!choisi.join(".launcher-test").exists());
        let h = lock(&st).home.clone();
        assert_eq!(
            store::apps_dir(&h, &store::load_settings(&h)),
            choisi.clone()
        );
        // un « dossier » qui est en fait un fichier est refusé et ne change rien
        let fichier = d.join("fichier.txt");
        std::fs::write(&fichier, "x").unwrap();
        let msg = apply_apps_dir(&st, Some(fichier.join("sous")));
        assert!(msg.starts_with("Dossier inutilisable"), "{msg}");
        assert_eq!(
            store::apps_dir(&h, &store::load_settings(&h)),
            choisi.clone()
        );
        // retour au dossier par défaut
        apply_apps_dir(&st, None);
        assert_eq!(
            store::apps_dir(&h, &store::load_settings(&h)),
            h.join("apps")
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
