//! Renders an SVG to a square PNG: `cargo run -p viyal-svg --example svg_to_png -- in.svg out.png 1024`.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, input, output, side] = args.as_slice() else {
        eprintln!("usage: svg_to_png IN.svg OUT.png SIDE");
        std::process::exit(2);
    };
    let side: u32 = side.parse().expect("SIDE is a number");
    let svg = std::fs::read(input).expect("read the SVG");
    let png = viyal_svg::thumbnail_png(&svg, true, side).expect("render the SVG");
    std::fs::write(output, png).expect("write the PNG");
}
