//! Icône de la barre des tâches : Slint ne donne à Windows que la petite icône (barre de titre),
//! la grande (barre des tâches, Alt+Tab) reste vide. On la lit dans les ressources du .exe.

#[cfg(windows)]
mod imp {
    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(cb: unsafe extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn SendMessageW(hwnd: isize, msg: u32, w: usize, l: isize) -> isize;
        fn LoadImageW(
            hinst: isize,
            name: *const u16,
            ty: u32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> isize;
        fn GetSystemMetrics(index: i32) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
        fn GetCurrentProcessId() -> u32;
    }

    const WM_SETICON: u32 = 0x0080;
    const IMAGE_ICON: u32 = 1;
    const SM_CXICON: i32 = 11;
    const SM_CXSMICON: i32 = 49;

    unsafe extern "system" fn each(hwnd: isize, _: isize) -> i32 {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == GetCurrentProcessId() && IsWindowVisible(hwnd) != 0 {
            let module = GetModuleHandleW(std::ptr::null());
            // Ressource n° 1 = l'icône intégrée par build.rs
            let id = std::ptr::without_provenance::<u16>(1);
            for (which, metric) in [(1usize, SM_CXICON), (0usize, SM_CXSMICON)] {
                let size = GetSystemMetrics(metric);
                let icon = LoadImageW(module, id, IMAGE_ICON, size, size, 0);
                if icon != 0 {
                    SendMessageW(hwnd, WM_SETICON, which, icon);
                }
            }
        }
        1
    }

    pub fn virtual_screen() -> (i32, i32, i32, i32) {
        // SAFETY: simple lecture de métriques système.
        unsafe {
            (
                GetSystemMetrics(76),
                GetSystemMetrics(77),
                GetSystemMetrics(78).max(1),
                GetSystemMetrics(79).max(1),
            )
        }
    }

    pub fn apply() {
        // SAFETY: appels Win32 sans pointeur partagé ; la fonction de rappel ne garde rien.
        unsafe {
            EnumWindows(each, 0);
        }
    }
}

/// À appeler une fois la fenêtre affichée.
pub fn apply() {
    #[cfg(windows)]
    imp::apply();
}

/// Zone couverte par tous les écrans : (x, y, largeur, hauteur) en pixels.
pub fn virtual_screen() -> (i32, i32, i32, i32) {
    #[cfg(windows)]
    {
        imp::virtual_screen()
    }
    #[cfg(not(windows))]
    {
        (0, 0, 100_000, 100_000)
    }
}
