fn main() {
    // The manifest is a Windows concern; the reference to
    // `winresource` must be compiled out on other hosts, or the build
    // script itself fails to compile there.
    #[cfg(windows)]
    embed_manifest();

    println!("cargo:rerun-if-changed=build.rs");
}

/// Embed an application manifest with Common Controls 6 (visual
/// styles) and per-monitor-v2 DPI awareness, as walk requires.
#[cfg(windows)]
fn embed_manifest() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        // set_manifest embeds the XML as RT_MANIFEST; the generic
        // set() would only create a string resource, which Windows
        // does not read — and without the manifest, Common Controls
        // 6 never activates and everything keeps the Win95 look.
        res.set_manifest(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
    <assemblyIdentity version="0.1.0.0" processorArchitecture="*" name="xui" type="win32"/>
    <dependency>
        <dependentAssembly>
            <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
        </dependentAssembly>
    </dependency>
    <application xmlns="urn:schemas-microsoft-com:asm.v3">
        <windowsSettings>
            <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
            <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">True</dpiAware>
        </windowsSettings>
    </application>
</assembly>"#,
        );
        res.compile().expect("failed to embed application manifest");
    }
}
