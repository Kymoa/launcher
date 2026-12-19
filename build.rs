fn main() {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/main.slint", config)
        .expect("échec de la compilation de l'interface Slint");

    // Informations de l'exécutable Windows. Non bloquant si rc.exe est introuvable.
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "Launcher");
        res.set("FileDescription", "Launcher - mes applications");
        res.set_icon("assets/launcher.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Métadonnées de l'executable non integrees : {e}");
        }
    }
}
