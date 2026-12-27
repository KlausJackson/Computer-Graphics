//! Window, OpenGL context, main loop and command line options.

use std::{
    num::NonZeroU32,
    path::PathBuf,
    process::ExitCode,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{bail, Context as _, Result};
use glam::Vec2;
use glow::HasContext;
use glutin::{
    config::{ConfigTemplateBuilder, GlConfig},
    context::{ContextApi, ContextAttributesBuilder, GlProfile, PossiblyCurrentContext, Version},
    display::{GetGlDisplay, GlDisplay},
    prelude::*,
    surface::{Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface},
};
use glutin_winit::{DisplayBuilder, GlWindow};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{DeviceEvent, DeviceId, ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    raw_window_handle::HasWindowHandle,
    window::{CursorGrabMode, Fullscreen, Window, WindowId},
};

use crate::{
    audio::Audio,
    compositor,
    gfx::{Quality, Renderer, Scene},
    hud::{Hud, HudRenderer},
    input::Input,
    report,
};

/// Longest simulation step; slower frames are split into several.
const MAX_STEP: f32 = 1.0 / 90.0;
/// Frames slower than this slow the game down instead of piling up steps.
const MAX_FRAME: f32 = 0.1;
const MINIMISED_PAUSE: Duration = Duration::from_millis(15);

const USAGE: &str = "\
Options:
  --autoplay             let the computer play
  --quality <low|high>   low suits integrated graphics (default high)
  --screenshot <FILE>    simulate without a visible window, save a PNG and exit
  --after <SECONDS>      simulated time before the screenshot (default 5)
  --size <WxH>           window or screenshot size (default 1280x720)";

/// What a game may use while updating.
pub struct Context<'a> {
    pub input: &'a Input,
    pub audio: &'a Audio,
}

pub trait Game: Sized + 'static {
    const TITLE: &'static str;

    fn new(gfx: &mut Renderer, audio: &mut Audio, options: &Options) -> Self;
    fn update(&mut self, context: &Context, dt: f32);
    fn draw(&self, scene: &mut Scene);
    fn hud(&self, hud: &Hud);

    /// Whether the mouse steers the game and should be hidden and locked to the window.
    fn captures_mouse(&self) -> bool {
        false
    }
    fn wants_quit(&self) -> bool {
        false
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub autoplay: bool,
    pub size: [u32; 2],
    pub quality: Quality,
    screenshot: Option<PathBuf>,
    after: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self { autoplay: false, size: [1280, 720], quality: Quality::High, screenshot: None, after: 5.0 }
    }
}

impl Options {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self> {
        let mut options = Self::default();
        while let Some(arg) = args.next() {
            let mut value = || args.next().with_context(|| format!("{arg} needs a value\n{USAGE}"));
            match arg.as_str() {
                "--autoplay" => options.autoplay = true,
                "--quality" => {
                    options.quality = match value()?.as_str() {
                        "low" => Quality::Low,
                        "high" => Quality::High,
                        other => bail!("unknown quality {other}\n{USAGE}"),
                    }
                }
                "--screenshot" => options.screenshot = Some(value()?.into()),
                "--after" => options.after = value()?.parse().context("--after expects seconds")?,
                "--size" => {
                    let text = value()?;
                    let (w, h) = text.split_once('x').context("--size expects WxH")?;
                    options.size = [w.parse()?, h.parse()?];
                    if options.size.contains(&0) {
                        bail!("--size must not be zero");
                    }
                }
                _ => bail!("unknown option {arg}\n{USAGE}"),
            }
        }
        Ok(options)
    }
}

/// Runs the game until its window closes, and shows whatever goes wrong.
pub fn launch<G: Game>() -> ExitCode {
    report::install(G::TITLE);
    match run::<G>() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            report::show(G::TITLE, &format!("{error:#}"));
            ExitCode::FAILURE
        }
    }
}

fn run<G: Game>() -> Result<()> {
    let options = Options::parse(std::env::args().skip(1))?;
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::<G> { options, session: None, error: None };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

struct App<G> {
    options: Options,
    session: Option<Session<G>>,
    error: Option<anyhow::Error>,
}

impl<G: Game> App<G> {
    /// Remembers the first error and leaves the loop; `run` reports it.
    fn check(&mut self, event_loop: &ActiveEventLoop, result: Result<()>) {
        if let Err(error) = result {
            self.error.get_or_insert(error);
            event_loop.exit();
        }
    }

    fn frame(&mut self, event_loop: &ActiveEventLoop) {
        let Some(session) = &mut self.session else { return };
        let result = session.frame();
        if session.game.wants_quit() {
            event_loop.exit();
        }
        self.check(event_loop, result);
    }

    fn start(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let mut session = Session::new(event_loop, &self.options)?;
        if let Some(path) = &self.options.screenshot {
            session.save_screenshot(path, self.options.after, self.options.size)?;
            event_loop.exit();
        }
        self.session = Some(session);
        Ok(())
    }
}

impl<G: Game> ApplicationHandler for App<G> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.session.is_none() {
            let result = self.start(event_loop);
            self.check(event_loop, result);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(session) = &mut self.session else { return };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => session.resize(size),
            WindowEvent::Focused(false) => session.input.lose_focus(),
            WindowEvent::MouseInput { state, button, .. } => {
                session.input.set_mouse_button(button, state == ElementState::Pressed);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(key) = event.physical_key {
                    let down = event.state == ElementState::Pressed;
                    if key == KeyCode::F11 && down && !event.repeat {
                        session.toggle_fullscreen();
                    }
                    session.input.set_key(key, down);
                }
            }
            // Only needed while Windows runs its own loop, such as when the window is dragged.
            WindowEvent::RedrawRequested => self.frame(event_loop),
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(session), DeviceEvent::MouseMotion { delta }) = (&mut self.session, event) {
            session.input.add_mouse_motion(Vec2::new(delta.0 as f32, delta.1 as f32));
        }
    }

    /// Draws from here rather than on `RedrawRequested`: Windows delays paint messages for as
    /// long as any other message is waiting, which can freeze the picture.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if !event_loop.exiting() {
            self.frame(event_loop);
        }
    }
}

/// Everything that exists while the window is open.
struct Session<G> {
    game: G,
    input: Input,
    audio: Audio,
    renderer: Renderer,
    hud: HudRenderer,
    time: f32,
    last_frame: Instant,
    mouse_captured: bool,
    /// Signalled once the GPU has finished the previous frame.
    previous_frame: Option<glow::Fence>,
    gl: Arc<glow::Context>,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    window: Window,
}

impl<G: Game> Session<G> {
    fn new(event_loop: &ActiveEventLoop, options: &Options) -> Result<Self> {
        let offscreen = options.screenshot.is_some();
        let attributes = Window::default_attributes()
            .with_title(G::TITLE)
            .with_visible(!offscreen)
            .with_inner_size(PhysicalSize::new(options.size[0], options.size[1]));
        let (window, surface, context, gl) = open_window(event_loop, attributes)?;
        let gl = Arc::new(gl);
        let mut renderer = Renderer::new(gl.clone(), window.inner_size().into(), options.quality)?;
        let mut audio = if offscreen { Audio::muted() } else { Audio::open() };
        Ok(Self {
            game: G::new(&mut renderer, &mut audio, options),
            input: Input::default(),
            hud: HudRenderer::new(gl.clone())?,
            audio,
            renderer,
            time: 0.0,
            last_frame: Instant::now(),
            mouse_captured: false,
            previous_frame: None,
            gl,
            surface,
            context,
            window,
        })
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) {
            self.surface.resize(&self.context, w, h);
        }
    }

    fn toggle_fullscreen(&self) {
        let fullscreen = match self.window.fullscreen() {
            Some(_) => None,
            None => Some(Fullscreen::Borderless(None)),
        };
        self.window.set_fullscreen(fullscreen);
    }

    fn frame(&mut self) -> Result<()> {
        let elapsed = self.last_frame.elapsed().as_secs_f32().min(MAX_FRAME);
        self.last_frame = Instant::now();
        self.advance(elapsed);
        self.sync_mouse_capture();

        let size = self.window.inner_size();
        if size.width > 0 && size.height > 0 {
            self.render(size.into(), None)?;
            self.surface.swap_buffers(&self.context)?;
            compositor::wait_for_frame();
            self.limit_queued_frames();
        } else {
            // Minimised: nothing to draw, and no vsync to wait for.
            std::thread::sleep(MINIMISED_PAUSE);
        }
        Ok(())
    }

    /// Waits until the GPU is at most one frame behind. Otherwise the driver queues several
    /// frames and then blocks for a long time, which shows as stutter and input lag.
    fn limit_queued_frames(&mut self) {
        const TIMEOUT_NANOSECONDS: i32 = 100_000_000;
        // SAFETY: the fences belong to this context and are deleted exactly once.
        unsafe {
            let current = self.gl.fence_sync(glow::SYNC_GPU_COMMANDS_COMPLETE, 0).ok();
            if let Some(fence) = std::mem::replace(&mut self.previous_frame, current) {
                self.gl.client_wait_sync(fence, glow::SYNC_FLUSH_COMMANDS_BIT, TIMEOUT_NANOSECONDS);
                self.gl.delete_sync(fence);
            }
        }
    }

    fn advance(&mut self, elapsed: f32) {
        self.time += elapsed;
        let steps = (elapsed / MAX_STEP).ceil().max(1.0);
        for _ in 0..steps as usize {
            let context = Context { input: &self.input, audio: &self.audio };
            self.game.update(&context, elapsed / steps);
            self.input.end_update();
        }
    }

    fn render(&mut self, size: [u32; 2], target: Option<glow::Framebuffer>) -> Result<()> {
        self.renderer.resize(size)?;
        let mut scene = Scene::new(self.renderer.primitives());
        self.game.draw(&mut scene);
        self.renderer.render(&scene, self.time, target);
        self.hud.render(size, |hud| self.game.hud(hud));
        Ok(())
    }

    fn sync_mouse_capture(&mut self) {
        let wanted = self.game.captures_mouse() && self.window.has_focus();
        if wanted == self.mouse_captured {
            return;
        }
        let grabbed = if wanted {
            self.window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined))
        } else {
            self.window.set_cursor_grab(CursorGrabMode::None)
        };
        // A refused grab is tried again next frame.
        if grabbed.is_ok() {
            self.window.set_cursor_visible(!wanted);
            self.mouse_captured = wanted;
        }
    }

    fn save_screenshot(&mut self, path: &PathBuf, after: f32, size: [u32; 2]) -> Result<()> {
        const STEP: f32 = 1.0 / 60.0;
        for _ in 0..(after / STEP) as usize {
            self.advance(STEP);
        }
        let target = self.renderer.create_capture_target(size)?;
        self.render(size, Some(target))?;
        let pixels = self.renderer.read_pixels(target, size);

        let file = std::fs::File::create(path).with_context(|| format!("cannot create {path:?}"))?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), size[0], size[1]);
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header()?.write_image_data(&pixels)?;
        Ok(())
    }
}

impl<G> Drop for Session<G> {
    fn drop(&mut self) {
        self.hud.destroy();
        // Everything else dies with the context.
        unsafe { self.gl.finish() };
    }
}

type OpenedWindow = (Window, Surface<WindowSurface>, PossiblyCurrentContext, glow::Context);

fn open_window(
    event_loop: &ActiveEventLoop,
    attributes: winit::window::WindowAttributes,
) -> Result<OpenedWindow> {
    let (window, config) = DisplayBuilder::new()
        .with_window_attributes(Some(attributes))
        .build(event_loop, ConfigTemplateBuilder::new(), |configs| {
            // The scene is rendered off screen, so the window itself needs no multisampling.
            configs.min_by_key(|config| config.num_samples()).expect("no OpenGL config")
        })
        .map_err(|error| anyhow::anyhow!("cannot open a window: {error}"))?;
    let window = window.context("no window was created")?;

    let display = config.display();
    let context_attributes = ContextAttributesBuilder::new()
        .with_profile(GlProfile::Core)
        .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
        .build(Some(window.window_handle()?.as_raw()));
    let surface_attributes =
        window.build_surface_attributes(SurfaceAttributesBuilder::<WindowSurface>::new())?;

    // SAFETY: the window outlives both the surface and the context (see `Session`'s field order).
    let (surface, context) = unsafe {
        let surface = display.create_window_surface(&config, &surface_attributes)?;
        let context = display
            .create_context(&config, &context_attributes)
            .context("OpenGL 3.3 is required")?
            .make_current(&surface)?;
        (surface, context)
    };
    // Running without vsync is fine if the driver refuses it.
    let _ = surface.set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::MIN));

    // SAFETY: the context was made current above.
    let gl =
        unsafe { glow::Context::from_loader_function_cstr(|name| display.get_proc_address(name).cast()) };
    Ok((window, surface, context, gl))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Options> {
        Options::parse(args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn options_are_parsed() {
        let options = parse(&["--autoplay", "--size", "640x480", "--after", "2.5"]).unwrap();
        assert!(options.autoplay);
        assert_eq!(options.size, [640, 480]);
        assert_eq!(options.after, 2.5);
    }

    #[test]
    fn bad_options_are_rejected() {
        for args in
            [&["--size", "0x10"][..], &["--size", "10"], &["--after"], &["--quality", "best"], &["--nope"]]
        {
            assert!(parse(args).is_err(), "{args:?}");
        }
    }
}
