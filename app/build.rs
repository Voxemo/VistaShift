fn main() {
    // Embed the VistaShift icon so the exe itself carries the logo in
    // Explorer, on the taskbar, and in the Alt+Tab switcher.
    #[cfg(windows)]
    {
        embed_resource::compile("assets/app.rc", embed_resource::NONE)
            .manifest_required()
            .expect("the Windows resources (VistaShift icon) did not compile");
    }
}