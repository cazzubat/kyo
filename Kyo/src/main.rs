use std::{error::Error, path::PathBuf};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next();
    let navigation = mode.as_deref() == Some(std::ffi::OsStr::new("--probe-navigation"));
    if !navigation && mode.as_deref() != Some(std::ffi::OsStr::new("--probe-engine")) {
        println!(
            "Kyo — integração Rust em desenvolvimento\nUso: kyo --probe-engine /caminho/Hub /perfil-de-teste-novo"
        );
        return Ok(());
    }
    let hub = PathBuf::from(args.next().ok_or("informe o executável Hub")?);
    let profile = PathBuf::from(args.next().ok_or("informe um perfil de teste exclusivo")?);
    let (control, controls) = std::sync::mpsc::channel();
    let mut requested = false;
    kyo::engine::run(
        hub,
        profile,
        |frame| {
            if navigation {
                eprintln!("probe-navigation-frame-url: {}", frame.url);
                if !requested {
                    let _ = control.send(kyo::engine::Control::Navigate("https://example.com/".into()));
                    requested = true;
                }
                let painted = frame.url == "https://example.com/"
                    && frame
                        .pixels
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .filter(|p| p[0] > 230 && p[1] > 230 && p[2] > 230)
                        .count()
                        > 10000;
                if painted {
                    println!("external-navigation-confirmed: {}", frame.url);
                }
                return !painted;
            }
            let pixels = frame.pixels.as_chunks::<4>().0;
            let painted = pixels.contains(&[22, 19, 29, 255]) && pixels.contains(&[226, 216, 255, 255]);
            if painted {
                println!("rendered-test-page-confirmed");
            }
            !painted
        },
        controls,
        Some(std::time::Duration::from_secs(30)),
    )
}
