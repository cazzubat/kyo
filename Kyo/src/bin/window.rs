//! Live Rust window used to validate engine presentation and input.
use iced::{
    Element, Length, Point, Subscription, Theme,
    widget::{button, column, container, image, mouse_area, responsive, row, text, text_input},
};
use kyo::engine::{self, Control, Frame};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

struct Window {
    latest: Arc<Mutex<Option<Result<Frame, String>>>>,
    picture: Option<image::Handle>,
    logo: image::Handle,
    status: String,
    controls: mpsc::Sender<Control>,
    address: String,
    pointer: Point,
    viewport: (u32, u32),
    pressed: bool,
    page_focused: bool,
}
#[derive(Debug, Clone)]
enum Message {
    Tick,
    Address(String),
    Go,
    Back,
    Forward,
    Move(Point),
    Press,
    Release,
    Wheel(f64),
    Event(iced::Event),
}
impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.controls.send(Control::Close);
    }
}
impl Window {
    fn new(hub: PathBuf, profile: PathBuf) -> Self {
        let latest = Arc::new(Mutex::new(None));
        let frames = latest.clone();
        let errors = latest.clone();
        let (controls, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let result = engine::run(
                hub,
                profile,
                move |frame| {
                    if let Ok(mut value) = frames.lock() {
                        *value = Some(Ok(frame));
                    }
                    true
                },
                receiver,
                None,
            );
            if let Err(error) = result
                && let Ok(mut value) = errors.lock()
            {
                *value = Some(Err(error.to_string()));
            }
        });
        Self {
            latest,
            picture: None,
            logo: image::Handle::from_bytes(include_bytes!("../../assets/kyo.png").as_slice()),
            status: "Abrindo página…".into(),
            controls,
            address: String::new(),
            pointer: Point::ORIGIN,
            viewport: (800, 600),
            pressed: false,
            page_focused: false,
        }
    }
    fn send(&self, control: Control) {
        let _ = self.controls.send(control);
    }
    fn mouse(&self, kind: u8, wheel: f64) {
        self.send(Control::Mouse {
            kind,
            x: self.pointer.x as i32,
            y: self.pointer.y as i32,
            buttons: u8::from(self.pressed),
            wheel,
        });
    }
    fn update(&mut self, message: Message) -> iced::Task<Message> {
        match message {
            Message::Tick => {
                if let Some(result) = self.latest.lock().ok().and_then(|mut frames| frames.take()) {
                    match result {
                        Ok(frame) => {
                            self.viewport = (frame.width, frame.height);
                            self.picture = Some(image::Handle::from_rgba(frame.width, frame.height, frame.pixels));
                            self.status = "Página de teste".into();
                        }
                        Err(error) => self.status = error,
                    }
                }
            }
            Message::Address(value) => {
                self.address = value;
                self.page_focused = false;
            }
            Message::Go => {
                match kyo::navigation::resolve(&self.address) {
                    Ok(url) => self.send(Control::Navigate(url)),
                    Err(error) => {
                        self.status = error.into();
                        return iced::Task::none();
                    }
                }
                self.page_focused = true;
            }
            Message::Back => self.send(Control::Back),
            Message::Forward => self.send(Control::Forward),
            Message::Move(point) => {
                self.pointer = point;
                self.mouse(2, 0.0);
            }
            Message::Press => {
                self.pressed = true;
                self.page_focused = true;
                self.mouse(0, 0.0);
            }
            Message::Release => {
                self.pressed = false;
                self.mouse(1, 0.0);
            }
            Message::Wheel(delta) => self.mouse(5, delta),
            Message::Event(iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }))
                if modifiers.control()
                    && matches!(&key, iced::keyboard::Key::Character(c) if c.eq_ignore_ascii_case("l")) =>
            {
                self.page_focused = false;
                return iced::widget::operation::focus("kyo-address");
            }
            Message::Event(iced::Event::Window(iced::window::Event::Resized(size))) => {
                self.send(Control::Resize(
                    (size.width - 260.).max(1.) as i32,
                    size.height.max(1.) as i32,
                ));
            }
            Message::Event(iced::Event::Keyboard(event)) if self.page_focused => {
                use iced::keyboard::{Event, Key, key::Named};
                let (kind, key, mods, content) = match event {
                    Event::KeyPressed {
                        key, modifiers, text, ..
                    } => (0, key, modifiers, text.map(|s| s.to_string())),
                    Event::KeyReleased { key, modifiers, .. } => (1, key, modifiers, None),
                    _ => return iced::Task::none(),
                };
                let code = match &key {
                    Key::Named(Named::Enter) => 13,
                    Key::Named(Named::Tab) => 9,
                    Key::Named(Named::Backspace) => 8,
                    Key::Named(Named::Delete) => 46,
                    Key::Named(Named::Escape) => 27,
                    Key::Named(Named::Space) => 32,
                    Key::Named(Named::ArrowLeft) => 37,
                    Key::Named(Named::ArrowUp) => 38,
                    Key::Named(Named::ArrowRight) => 39,
                    Key::Named(Named::ArrowDown) => 40,
                    Key::Named(Named::Home) => 36,
                    Key::Named(Named::End) => 35,
                    Key::Named(Named::PageUp) => 33,
                    Key::Named(Named::PageDown) => 34,
                    Key::Character(s) => s
                        .chars()
                        .next()
                        .filter(|c| c.is_ascii())
                        .map(|c| c.to_ascii_uppercase() as u8)
                        .unwrap_or(0),
                    _ => 0,
                };
                let modifiers = i32::from(mods.alt())
                    | i32::from(mods.control()) << 1
                    | i32::from(mods.shift()) << 2
                    | i32::from(mods.logo()) << 3;
                if let Some(content) = content {
                    for ch in content.chars() {
                        self.send(Control::Key {
                            kind,
                            key: code,
                            modifiers,
                            code_point: ch as u32,
                        });
                    }
                } else {
                    self.send(Control::Key {
                        kind,
                        key: code,
                        modifiers,
                        code_point: 0,
                    });
                }
            }
            _ => {}
        }
        iced::Task::none()
    }
    fn view(&self) -> Element<'_, Message> {
        let sidebar = column![
            row![image(self.logo.clone()).width(32).height(32), text("Kyo").size(24)].spacing(10),
            row![
                button("Voltar").on_press(Message::Back),
                button("Avançar").on_press(Message::Forward)
            ]
            .spacing(6),
            text_input("Buscar ou inserir endereço", &self.address)
                .id("kyo-address")
                .on_input(Message::Address)
                .on_submit(Message::Go),
            button("Ir").on_press(Message::Go),
            text(&self.status).size(12)
        ]
        .spacing(18)
        .padding(18)
        .width(260);
        let content: Element<'_, Message> = if let Some(picture) = &self.picture {
            let picture = picture.clone();
            let (width, height) = self.viewport;
            responsive(move |size| {
                mouse_area(
                    image(picture.clone())
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .content_fit(iced::ContentFit::Fill),
                )
                .on_move(move |p| {
                    Message::Move(Point::new(
                        p.x * width as f32 / size.width.max(1.),
                        p.y * height as f32 / size.height.max(1.),
                    ))
                })
                .on_press(Message::Press)
                .on_release(Message::Release)
                .on_scroll(|delta| {
                    Message::Wheel(match delta {
                        iced::mouse::ScrollDelta::Lines { y, .. } => -f64::from(y) * 120.,
                        iced::mouse::ScrollDelta::Pixels { y, .. } => -f64::from(y),
                    })
                })
                .into()
            })
            .into()
        } else {
            container(text("Abrindo página…"))
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        };
        container(row![sidebar, content].height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}
fn main() -> iced::Result {
    let mut args = std::env::args_os().skip(1);
    let Some(hub) = args.next() else {
        eprintln!("Uso: kyo-window /caminho/Hub /perfil-de-teste-novo");
        return Ok(());
    };
    let Some(profile) = args.next() else {
        eprintln!("Informe um perfil de teste novo.");
        return Ok(());
    };
    let (hub, profile) = (PathBuf::from(hub), PathBuf::from(profile));
    iced::application(
        move || Window::new(hub.clone(), profile.clone()),
        Window::update,
        Window::view,
    )
    .title("Kyo — teste de integração")
    .theme(Theme::Dark)
    .style(|_, _| iced::theme::Style {
        background_color: iced::Color::from_rgb8(22, 19, 29),
        text_color: iced::Color::from_rgb8(238, 230, 255),
    })
    .subscription(|_| {
        Subscription::batch([
            iced::time::every(Duration::from_millis(16)).map(|_| Message::Tick),
            iced::event::listen().map(Message::Event),
        ])
    })
    .window(iced::window::Settings {
        size: iced::Size::new(1100., 800.),
        icon: iced::window::icon::from_file_data(include_bytes!("../../assets/kyo.png"), None).ok(),
        ..Default::default()
    })
    .run()
}
