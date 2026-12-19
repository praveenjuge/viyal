use rune::tok;
use rune::{AppSpec, Cx, El, col, text};

#[derive(Default)]
struct State;

fn view(_: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(true);
    col().w_full().h_full().center().fill(t.bg).child(text("Viyal").color(t.text))
}

fn main() {
    rune::run(AppSpec::new("Viyal", (960.0, 640.0), State::default, view));
}
