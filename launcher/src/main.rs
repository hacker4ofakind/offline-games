mod games;
mod launcher;

fn main() -> std::io::Result<()> {
    arcade::run(&mut launcher::Launcher::open(games::GAMES))
}
