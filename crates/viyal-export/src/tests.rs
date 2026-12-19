use std::path::PathBuf;
use std::process::Command;

use super::*;

const ARROW: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14"/><path d="m12 5 7 7-7 7"/></svg>"#;
const BRAND: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 24 24" class="logo"><defs><linearGradient id="g"><stop offset="0" stop-color="#f00"/></linearGradient></defs><rect width="24" height="24" fill="url(#g)" style="fill-opacity:0.5;stroke-width:1"/><use xlink:href="#g"/><text font-family="Inter" fill="#333">{A &amp; B}</text></svg>"##;

#[test]
fn component_names() {
    assert_eq!(component_name("arrow right"), "ArrowRight");
    assert_eq!(component_name("2fa lock"), "Icon2faLock");
    assert_eq!(component_name("--"), "Icon");
    assert_eq!(slug("Arrow Right / 24"), "arrow-right-24");
}

#[test]
fn jsx_uses_camel_case_and_spreads_props() {
    let jsx = to_jsx(ARROW, "arrow right");
    assert!(jsx.starts_with("export function ArrowRight(props) {"), "{jsx}");
    for want in ["strokeWidth=\"2\"", "strokeLinecap=\"round\"", "{...props}", "<path d=\"m12 5 7 7-7 7\" />"] {
        assert!(jsx.contains(want), "missing {want}: {jsx}");
    }
    assert!(!jsx.contains("stroke-width"), "{jsx}");
    let brand = to_jsx(BRAND, "brand");
    for want in ["className=\"logo\"", "xlinkHref=\"#g\"", "stopColor=\"#f00\"", "style={{fillOpacity: \"0.5\", strokeWidth: \"1\"}}", "fontFamily=\"Inter\"", "{\"{A & B}\"}"] {
        assert!(brand.contains(want), "missing {want}: {brand}");
    }
}

#[test]
fn tailwind_jsx_follows_text_colour_and_size_classes() {
    let jsx = to_tailwind_jsx(BRAND, "brand");
    assert!(jsx.contains("className=\"size-6\""), "{jsx}");
    assert!(jsx.contains("fill=\"currentColor\""), "{jsx}");
    assert!(jsx.contains("fill=\"url(#g)\""), "gradients stay: {jsx}");
    assert!(!jsx.contains("#333"), "{jsx}");
    let arrow = to_tailwind_jsx(ARROW, "arrow");
    assert!(!arrow.contains("width=\"24\""), "size comes from classes: {arrow}");
}

/// Writes components to `tools/jsx-check/out` and runs `tsc` on them with React's types.
/// Skipped (with a note) when `tools/jsx-check` has no `node_modules`.
#[test]
fn jsx_compiles_under_tsc() {
    let tool = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/jsx-check");
    let tsc = tool.join("node_modules/.bin/tsc");
    if !tsc.exists() {
        eprintln!("skipping: run `npm install` in tools/jsx-check to enable the tsc check");
        return;
    }
    let out = tool.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let cases = [("arrow right", ARROW), ("brand", BRAND)];
    let mut src = String::new();
    for (name, svg) in cases {
        src.push_str(&to_jsx(svg, name));
        src.push_str(&to_tailwind_jsx(svg, &format!("{name} tw")));
    }
    std::fs::write(out.join("icons.tsx"), &src).unwrap();
    let status = Command::new(&tsc).arg("-p").arg(&tool).output().unwrap();
    assert!(status.status.success(), "tsc failed:\n{}\n{}\n{src}", String::from_utf8_lossy(&status.stdout), String::from_utf8_lossy(&status.stderr));
}

#[test]
fn export_writes_svg_and_png_scales_with_colour() {
    let dir = tempfile::tempdir().unwrap();
    let png_src = viyal_svg::thumbnail_png(ARROW.as_bytes(), true, 96).unwrap();
    let icons = [
        ExportIcon { name: "arrow right", set: "Lucide", is_svg: true, bytes: ARROW.as_bytes() },
        ExportIcon { name: "arrow right", set: "Lucide", is_svg: true, bytes: ARROW.as_bytes() },
        ExportIcon { name: "photo", set: "Mine", is_svg: false, bytes: &png_src },
    ];
    let opts = ExportOptions { png: true, size: 32, color: Some("#ff0000".into()), pattern: "{set}-{name}".into(), ..ExportOptions::default() };
    let files = export(&icons, dir.path(), &opts).unwrap();
    let names: Vec<String> = files.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    for want in ["lucide-arrow-right.svg", "lucide-arrow-right.png", "lucide-arrow-right@2x.png", "lucide-arrow-right@3x.png", "lucide-arrow-right 2.svg", "mine-photo.png"] {
        assert!(names.contains(&want.to_string()), "missing {want}: {names:?}");
    }
    let svg = std::fs::read_to_string(dir.path().join("lucide-arrow-right.svg")).unwrap();
    assert!(svg.contains("stroke=\"#ff0000\""), "{svg}");
    let at3 = std::fs::read(dir.path().join("lucide-arrow-right@3x.png")).unwrap();
    assert_eq!(viyal_svg::png_size(&at3), Some((96, 96)));
    // A red stroke really is red in the PNG.
    let raster = viyal_svg::rasterize_png(&at3, 96).unwrap();
    let reddest = raster.rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 200).map(|p| (p[0], p[1], p[2])).max().unwrap();
    assert!(reddest.0 > 200 && reddest.1 < 40 && reddest.2 < 40, "{reddest:?}");
    // PNG sources never upscale past their own size.
    let photo = std::fs::read(dir.path().join("mine-photo@3x.png")).unwrap();
    assert_eq!(viyal_svg::png_size(&photo), Some((96, 96)));
}
