use super::*;

const LUCIDE_ARROW: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!-- Generator: an editor -->
<svg xmlns="http://www.w3.org/2000/svg" xmlns:sodipodi="http://sodipodi" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" sodipodi:docname="arrow.svg">
  <metadata>junk</metadata>
  <title>Arrow</title>
  <g>
    <path d="M5.000000 12.0000001h14.0000" />
    <path d="m12 5 7 7-7 7" />
  </g>
  <g></g>
</svg>"#;

#[test]
fn sanitize_strips_scripts_handlers_and_external_refs() {
    let evil = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" onload="alert(1)">
        <script>alert(1)</script>
        <foreignObject><div>x</div></foreignObject>
        <a href="javascript:alert(1)"><path d="M0 0h1"/></a>
        <use href="https://evil.example/x.svg#a"/>
        <use href="#ok"/>
        <path id="ok" style="fill:url(https://evil.example/a)" d="M1 1h2"/>
        <set attributeName="href" to="javascript:alert(1)"/>
    </svg>"##;
    let out = sanitize(evil).unwrap();
    for bad in ["script", "onload", "foreignObject", "javascript", "evil.example", "<set"] {
        assert!(!out.contains(bad), "{bad} survived: {out}");
    }
    assert!(out.contains(r##"href="#ok""##), "{out}");
}

#[test]
fn entities_from_a_dtd_are_refused() {
    let xxe = r#"<!DOCTYPE svg [<!ENTITY x SYSTEM "file:///etc/passwd">]><svg xmlns="http://www.w3.org/2000/svg">&x;</svg>"#;
    assert!(matches!(process(xxe.as_bytes()), Err(SvgError::Unsafe(_))));
}

#[test]
fn non_svg_root_is_refused() {
    assert_eq!(process(b"<html></html>"), Err(SvgError::NotSvg));
    assert!(process(b"not xml at all <").is_err());
}

#[test]
fn optimize_strips_editor_cruft_and_rounds() {
    let p = process(LUCIDE_ARROW.as_bytes()).unwrap();
    let o = &p.optimized;
    for gone in ["metadata", "title", "sodipodi", "<?xml", "<!--", "<g"] {
        assert!(!o.contains(gone), "{gone} survived: {o}");
    }
    assert!(o.contains(r#"d="M5 12h14""#), "{o}");
    assert!(o.contains(r#"d="m12 5 7 7-7 7""#), "{o}");
    assert!(o.len() < LUCIDE_ARROW.len() / 2);
}

#[test]
fn facts_read_size_and_stroke_style() {
    let p = process(LUCIDE_ARROW.as_bytes()).unwrap();
    assert_eq!(p.facts.view_box, [0.0, 0.0, 24.0, 24.0]);
    assert_eq!((p.facts.width, p.facts.height), (24.0, 24.0));
    assert_eq!(p.facts.style, Style::Stroke);
    assert!(p.facts.colors.is_empty(), "currentColor is not a colour: {:?}", p.facts.colors);
}

#[test]
fn facts_see_fill_and_colours() {
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="#F00" d="M0 0h8v8H0z"/><circle cx="12" cy="12" r="3" fill="#ff0000"/><rect width="2" height="2" fill="#00f" stroke="#000"/></svg>"##;
    let f = process(svg).unwrap().facts;
    assert_eq!(f.style, Style::Mixed);
    assert_eq!(f.colors, vec!["#ff0000", "#0000ff", "#000000"]);
    let plain = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M0 0h8v8H0z"/></svg>"#;
    assert_eq!(process(plain).unwrap().facts.style, Style::Fill);
}

#[test]
fn missing_view_box_comes_from_width_and_height() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="32px" height="16"><path d="M0 0h8v8H0z"/></svg>"#;
    let p = process(svg).unwrap();
    assert_eq!(p.facts.view_box, [0.0, 0.0, 32.0, 16.0]);
    assert!(p.optimized.contains(r#"viewBox="0 0 32 16""#), "{}", p.optimized);
}

#[test]
fn rounding_keeps_numbers_apart() {
    assert_eq!(round_numbers("M1.00001.5 2"), "M1 .5 2");
    assert_eq!(round_numbers("M 10.123456,-3.5 L 4 4"), "M10.123-3.5L4 4");
    assert_eq!(round_numbers("1e-7 2"), "0 2");
    assert_eq!(round_numbers("translate(1.00000, 2)"), "translate(1 2)");
}

#[test]
fn optimized_renders_like_the_original() {
    let samples: &[&[u8]] = &[
        LUCIDE_ARROW.as_bytes(),
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g transform="translate(0,0)"><path fill="#1d4ed8" d="M12.0000004 2.12345678a9.87654321 9.87654321 0 1 0 0.0000001 0z"/></g></svg>"##,
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><defs><linearGradient id="g"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f"/></linearGradient></defs><rect x="2" y="2" width="20" height="20" rx="4" fill="url(#g)"/></svg>"##,
    ];
    for svg in samples {
        let original = rasterize(svg, 128).unwrap();
        let optimized = rasterize(process(svg).unwrap().optimized.as_bytes(), 128).unwrap();
        let diff = mean_abs_diff(&original, &optimized).expect("same size");
        assert!(diff < 0.5, "optimized drifted by {diff}: {}", String::from_utf8_lossy(svg));
    }
}

#[test]
fn thumbnails_are_pngs() {
    let png = thumbnail_png(LUCIDE_ARROW.as_bytes(), true, 128).unwrap();
    assert!(looks_like_png(&png));
    assert_eq!(png_size(&png), Some((128, 128)));
    let small = thumbnail_png(&png, false, 64).unwrap();
    assert_eq!(png_size(&small), Some((64, 64)));
}

#[test]
fn names_come_from_file_names() {
    assert_eq!(name_from_filename("arrow-right.svg"), "arrow right");
    assert_eq!(name_from_filename("ArrowRight24.svg"), "arrow right 24");
    assert_eq!(name_from_filename("ic_home_filled.png"), "ic home filled");
    assert_eq!(name_from_filename(".svg"), "untitled");
}

#[test]
fn recolor_replaces_paints_but_not_none() {
    let out = recolor(r##"<svg viewBox="0 0 1 1" fill="none" stroke="#000"><path style="stroke:red;opacity:.5" d="M0 0"/></svg>"##, "#ff00aa");
    assert!(out.contains(r#"fill="none""#), "{out}");
    assert!(out.contains(r##"stroke="#ff00aa""##), "{out}");
    assert!(out.contains("stroke:#ff00aa;opacity:.5"), "{out}");
    let bare = recolor(r#"<svg viewBox="0 0 1 1"><path d="M0 0"/></svg>"#, "red");
    assert!(bare.contains(r#"fill="red""#), "{bare}");
}

#[test]
fn sniffing() {
    assert!(looks_like_svg(LUCIDE_ARROW.as_bytes()));
    assert!(!looks_like_svg(b"\x89PNG\r\n\x1a\n"));
    assert!(looks_like_png(b"\x89PNG\r\n\x1a\nrest"));
}
