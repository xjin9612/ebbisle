//! 用 Windows 的合成器畫小島。動畫交給合成器跑，程式本身不必逐格重畫。
//!
//! 裝置建立與玻璃筆刷的做法參考 PixelPerch（MIT），見 THIRD_PARTY.md。

use ebbisle::motion::{self, Lift, Motion};
use ebbisle::pet::{self, Clip};
use ebbisle::scene::{self, Align, Ink, Item, Rect, Scene};
use ebbisle::settings::Theme;
use std::cell::{Cell, RefCell};
use std::time::Instant;
use windows::Foundation::Numerics::{Matrix3x2, Vector2, Vector3};
use windows::Foundation::{Size, TimeSpan};
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    AnimationDelayBehavior, AnimationIterationBehavior, CompositionBrush, CompositionDrawingSurface, CompositionEasingFunction, CompositionEllipseGeometry,
    CompositionGraphicsDevice, CompositionLineGeometry, CompositionObject, CompositionRoundedRectangleGeometry, CompositionSpriteShape, CompositionStretch,
    CompositionStrokeCap, CompositionSurfaceBrush, Compositor, ContainerVisual, KeyFrameAnimation, ShapeVisual, SpriteVisual,
};
use windows::Win32::Foundation::{HWND, POINT, WINCODEC_ERR_BADIMAGE};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_F, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_BUFFER_PRECISION_8BPC_UNORM,
    D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED, D2D1_COLOR_SPACE_SRGB, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1CreateFactory, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_LINE_SPACING_METHOD_UNIFORM, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTypography,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_GPU_PREFERENCE_MINIMUM_POWER, IDXGIAdapter1, IDXGIDevice, IDXGIDevice3, IDXGIFactory6,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, GUID_WICPixelFormat32bppRGBA, IWICBitmap, IWICBitmapSource, IWICImagingFactory,
    WICBitmapCacheOnLoad, WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::WinRT::Composition::{ICompositionDrawingSurfaceInterop, ICompositorDesktopInterop, ICompositorInterop};
use windows::core::{Error, HSTRING, Interface, PCWSTR, Result, w};

/// 進場時最多分成幾條，再多的一起動。
const STRIPS: usize = 8;
/// 彈性曲線取幾個點。
const SAMPLES: usize = 16;
/// 兩個按鈕離這麼近，滑過的底色才滑過去；太遠就在新的位置出現。
const NEAR: f32 = 24.0;
/// 疊在後面的提醒，每一層內縮和往下露出多少。
const STACK_INSET: f32 = 14.0;
pub const STACK_STEP: f32 = 6.0;
const TAB_ROUND: f32 = 8.0;
/// 一行的高和基線的位置，單位是字級；這樣算漢字和大寫字母都在正中間。
const LINE_HEIGHT: f32 = 1.4;
const BASELINE: f32 = 1.06;
const WHITE: D2D1_COLOR_F = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.95 };
const HOVER_MS: i64 = 120;
/// 滑過和按下時，按鈕上多蓋一層的不透明度。
const HOVER: (f32, f32) = (0.10, 0.24);
/// 最大的 spritesheet（1536×9984）解開後約 61 MB。
const WEBP_MEMORY: usize = 64 * 1024 * 1024;
/// 寵物往上藏一點在小島後面，擺盪時繩子才不會離開小島。
const TUCK: f32 = 4.0;
/// 小島幫寵物加的鞦韆：座板的位置和厚度。
const SEAT: Rect = Rect { x: 8.0, y: pet::SIZE.1 - 4.0, w: pet::SIZE.0 - 16.0, h: 8.0 };
/// 背後沒有模糊時，底色至少要這麼不透明，字才清楚。
const OPAQUE: f32 = 0.95;

/// 用 Direct2D 把版面畫到指定的畫布上，和視窗無關。
struct Painter {
    theme: Theme,
    factory: ID2D1Factory1,
    dwrite: IDWriteFactory,
    /// 等寬數字。
    tabular: IDWriteTypography,
}

/// 換內容時怎麼過去。
#[derive(Clone, Copy, PartialEq)]
pub enum Swap {
    /// 同樣的內容，直接換上。
    Nothing,
    /// 換了一種樣子，新的淡入。
    Fade,
    /// 同一個版面換了一部分，新舊交疊。
    Cross,
    /// 換到右邊（1）或左邊（-1）的一頁。
    Slide(f32),
}

pub struct Renderer {
    painter: Painter,
    d3d: ID3D11Device,
    d2d: ID2D1Device,
    compositor: Compositor,
    graphics: CompositionGraphicsDevice,
    easing: CompositionEasingFunction,
    linear: CompositionEasingFunction,
    target: DesktopWindowTarget,
    glass: SpriteVisual,
    tint: SpriteVisual,
    /// 液態玻璃邊緣的折射光。
    glow: SpriteVisual,
    clip: CompositionRoundedRectangleGeometry,
    /// 內容切成幾條，共用同一張圖，進場時各自動。
    content: Vec<SpriteVisual>,
    /// 目前這張圖，和每一條的上下緣。
    canvas: RefCell<Option<Canvas>>,
    /// 選中的分頁。
    tab: SpriteVisual,
    tab_clip: CompositionRoundedRectangleGeometry,
    /// 選中的分頁上次停的位置。
    tab_at: Cell<f32>,
    /// 小島上次的高。
    height: Cell<f32>,
    /// 上一次換頁是什麼時候。
    slid: Cell<Option<Instant>>,
    /// 上一次的內容，換內容時淡出。
    ghost: SpriteVisual,
    /// 疊在提醒後面的邊，由近到遠。
    stack: [(SpriteVisual, CompositionRoundedRectangleGeometry); 2],
    /// 邊緣一圈細光，讓玻璃和背景分得開。
    rim: CompositionSpriteShape,
    rim_line: CompositionRoundedRectangleGeometry,
    mark: MarkShape,
    shimmer: Shimmer,
    /// 滑鼠所在的按鈕上多蓋的一層；一般的按鈕和實色的按鈕各用一種顏色。
    hover: SpriteVisual,
    hover_inks: Option<(CompositionBrush, CompositionBrush)>,
    hover_clip: CompositionRoundedRectangleGeometry,
    /// 滑過的底色在哪個按鈕上，和什麼時候離開的。
    hovered: Cell<Option<(Rect, Option<Instant>)>>,
    /// 倒數線。
    timer: SpriteVisual,
    /// 整隻寵物，繞著小島下緣擺盪。
    pet: ContainerVisual,
    seat: SpriteVisual,
    /// 所有影格排成一長條，每次只露出一格。
    strip: SpriteVisual,
    frame: ContainerVisual,
}

/// 小島內容的那張圖。
struct Canvas {
    surface: CompositionDrawingSurface,
    size: Vector2,
    bands: Vec<(f32, f32)>,
}

/// 屬性怎麼變到新的值。
#[derive(Clone, Copy)]
enum Way {
    /// 毫秒。
    Ease(i64),
    /// 毫秒，和超過百分之幾再回來。
    Spring(i64, f32),
}

/// 寵物現在的樣子。
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub clip: Clip,
    /// 擺盪的角度，和來回一次的毫秒數。
    pub swing: (f32, i64),
    /// 要不要加鞦韆；座板同時顯示剩餘額度的百分比。
    pub seat: Option<(u8, Ink)>,
}

fn ms(value: i64) -> TimeSpan {
    TimeSpan { duration: value * 10_000 }
}

fn d3d_device() -> Result<ID3D11Device> {
    unsafe {
        // 優先用內顯，獨顯可以繼續休眠
        let factory: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
        let adapter: IDXGIAdapter1 = factory.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_MINIMUM_POWER)?;
        let mut device = None;
        let levels = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0];
        D3D11CreateDevice(
            &adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            Default::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )?;
        device.ok_or_else(|| windows::Win32::Foundation::E_FAIL.into())
    }
}

impl Renderer {
    /// 這個執行緒要先有 DispatcherQueue。
    pub fn new(hwnd: HWND, theme: Theme, blur: bool) -> Result<Self> {
        let d3d = d3d_device()?;
        let painter = Painter::new(theme)?;
        let d2d = unsafe { painter.factory.CreateDevice(&d3d.cast::<IDXGIDevice>()?)? };
        let c = Compositor::new()?;
        let graphics = unsafe { c.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&d2d)? };
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, true)? };

        // island（圓角裁切）裡由下往上是模糊、底色、內容；前兩層鋪滿視窗，露出多少由裁切決定
        let full = Vector2 { x: 1.0, y: 1.0 };
        let island: ContainerVisual = c.CreateContainerVisual()?;
        island.SetRelativeSizeAdjustment(full)?;
        let clip = c.CreateRoundedRectangleGeometry()?;
        island.SetClip(&c.CreateGeometricClipWithGeometry(&clip)?)?;
        let layers = island.Children()?;
        let glass = c.CreateSpriteVisual()?;
        glass.SetRelativeSizeAdjustment(full)?;
        layers.InsertAtTop(&glass)?;
        let tint = c.CreateSpriteVisual()?;
        tint.SetRelativeSizeAdjustment(full)?;
        layers.InsertAtTop(&tint)?;
        let glow = c.CreateSpriteVisual()?;
        layers.InsertAtTop(&glow)?;
        let shaped = || -> Result<(SpriteVisual, CompositionRoundedRectangleGeometry)> {
            let (visual, clip) = (c.CreateSpriteVisual()?, c.CreateRoundedRectangleGeometry()?);
            visual.SetClip(&c.CreateGeometricClipWithGeometry(&clip)?)?;
            visual.SetOpacity(0.0)?;
            Ok((visual, clip))
        };
        let (tab, tab_clip) = shaped()?;
        layers.InsertAtTop(&tab)?;
        let (hover, hover_clip) = shaped()?;
        layers.InsertAtTop(&hover)?;
        let ghost = c.CreateSpriteVisual()?;
        layers.InsertAtTop(&ghost)?;
        let content = (0..STRIPS).map(|_| c.CreateSpriteVisual()).collect::<Result<Vec<_>>>()?;
        content.iter().try_for_each(|strip| layers.InsertAtTop(strip))?;
        let (rim_line, outline) = (c.CreateRoundedRectangleGeometry()?, c.CreateShapeVisual()?);
        let rim = c.CreateSpriteShapeWithGeometry(&rim_line)?;
        outline.SetRelativeSizeAdjustment(full)?;
        outline.Shapes()?.Append(&rim)?;
        layers.InsertAtTop(&outline)?;
        let mark = MarkShape::new(&c)?;
        layers.InsertAtTop(&mark.visual)?;
        let shimmer = Shimmer::new(&c)?;
        layers.InsertAtTop(&shimmer.visual)?;
        let timer = c.CreateSpriteVisual()?;
        layers.InsertAtTop(&timer)?;
        let pet = c.CreateContainerVisual()?;
        let seat = c.CreateSpriteVisual()?;
        let frame = c.CreateContainerVisual()?;
        frame.SetClip(&c.CreateInsetClip()?)?;
        let strip = c.CreateSpriteVisual()?;
        frame.Children()?.InsertAtTop(&strip)?;
        pet.Children()?.InsertAtTop(&seat)?;
        pet.Children()?.InsertAtTop(&frame)?;
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(full)?;
        root.Children()?.InsertAtTop(&pet)?;
        let stack = [shaped()?, shaped()?];
        for (visual, _) in stack.iter().rev() {
            root.Children()?.InsertAtTop(visual)?;
        }
        root.Children()?.InsertAtTop(&island)?;
        target.SetRoot(&root)?;

        let easing = c.CreateCubicBezierEasingFunction(Vector2 { x: 0.2, y: 0.8 }, Vector2 { x: 0.2, y: 1.0 })?.cast()?;
        let linear = c.CreateLinearEasingFunction()?.cast()?;
        let mut renderer = Self {
            painter,
            d3d,
            d2d,
            compositor: c,
            graphics,
            easing,
            linear,
            target,
            glass,
            tint,
            glow,
            clip,
            content,
            canvas: RefCell::new(None),
            tab,
            tab_clip,
            tab_at: Cell::new(0.0),
            height: Cell::new(0.0),
            slid: Cell::new(None),
            ghost,
            stack,
            rim,
            rim_line,
            mark,
            shimmer,
            hover,
            hover_inks: None,
            hover_clip,
            hovered: Cell::new(None),
            timer,
            pet,
            seat,
            strip,
            frame,
        };
        renderer.set_theme(theme, blur)?;
        Ok(renderer)
    }

    /// 換材質只換筆刷，不必重建裝置。`blur` 是 Windows 能不能模糊背後的畫面。
    pub fn set_theme(&mut self, theme: Theme, blur: bool) -> Result<()> {
        self.painter.theme = theme;
        let (rgb, alpha) = theme.ink(Ink::Glass);
        let blur = blur && alpha < 1.0;
        let behind = if blur { Some(self.compositor.CreateHostBackdropBrush()?.cast::<CompositionBrush>()?) } else { None };
        self.glass.SetBrush(behind.as_ref())?;
        let alpha = if blur { alpha } else { alpha.max(OPAQUE) };
        let [_, r, g, b] = rgb.to_be_bytes();
        let color = Color { A: (alpha * 255.0) as u8, R: r, G: g, B: b };
        let [_, r, g, b] = theme.ink(Ink::Text).0.to_be_bytes();
        let ink = self.compositor.CreateColorBrushWithColor(Color { A: 255, R: r, G: g, B: b })?.cast::<CompositionBrush>()?;
        let [_, r, g, b] = theme.ink(Ink::OnPrimary).0.to_be_bytes();
        let on_solid = self.compositor.CreateColorBrushWithColor(Color { A: 255, R: r, G: g, B: b })?.cast::<CompositionBrush>()?;
        self.hover_inks = Some((ink.clone(), on_solid));
        self.timer.SetBrush(&ink)?;
        self.timer.SetOpacity(theme.ink(Ink::Soft).1)?;
        let (rgb, alpha) = theme.ink(Ink::Chosen);
        let [_, r, g, b] = rgb.to_be_bytes();
        let chosen = Color { A: (alpha * 255.0) as u8, R: r, G: g, B: b };
        self.tab.SetBrush(&self.compositor.CreateColorBrushWithColor(chosen)?.cast::<CompositionBrush>()?)?;
        // 疊在後面的比正面淡，才分得出前後
        for ((visual, _), alpha) in self.stack.iter().zip([0.75, 0.5]) {
            let color = Color { A: (alpha * 255.0) as u8, ..color };
            visual.SetBrush(&self.compositor.CreateColorBrushWithColor(color)?.cast::<CompositionBrush>()?)?;
        }
        self.mark.set_brush(&ink)?;
        let line = self.painter.rim().1;
        let part = |v: f32| (v * 255.0).round() as u8;
        let line = Color { A: part(line.a), R: part(line.r), G: part(line.g), B: part(line.b) };
        self.rim.SetStrokeBrush(&self.compositor.CreateColorBrushWithColor(line)?.cast::<CompositionBrush>()?)?;
        self.tint.SetBrush(&self.compositor.CreateColorBrushWithColor(color)?.cast::<CompositionBrush>()?)
    }

    /// 畫出 `scene`，並把小島移到視窗上緣中央。
    /// `slide`：大小用動畫過去；`swap`：換了內容時怎麼過去。
    pub fn show(&self, scene: &Scene, window_width: f32, scale: f32, slide: bool, swap: Swap, motion: &Motion) -> Result<()> {
        let size = Vector2 { x: (scene.w * scale).round(), y: (scene.h * scale).round() };
        let left = ((window_width - size.x) / 2.0).round();
        let radius = scene.radius * scale;
        let grows = size.y > self.height.replace(size.y);
        let way = match (slide, grows) {
            (false, _) => Way::Ease(1),
            // 內容自己在滑，邊框跟著走，不彈
            (true, _) if swap == Swap::Nothing => Way::Ease(motion.ms(motion::MOVE)),
            (true, true) => Way::Spring(motion.ms(motion::OPEN), motion.bounce),
            (true, false) => Way::Ease(motion.ms(motion::CLOSE)),
        };
        let was = self.clearness(motion);
        if matches!(swap, Swap::Cross | Swap::Slide(_))
            && let Some(old) = &*self.canvas.borrow()
        {
            // 舊的內容留在原地淡出
            self.ghost.SetBrush(&self.brush(&old.surface, 0.0)?)?;
            self.ghost.SetSize(old.size)?;
            self.ghost.SetOffset(Vector3 { x: ((window_width - old.size.x) / 2.0).round(), y: 0.0, z: 0.0 })?;
        }
        let canvas = Vector2 { y: ((scene.h + scene.room) * scale).round(), ..size };
        let surface = self.surface(canvas, scale, |context| self.painter.paint(context, scene, true))?;
        self.place(surface, canvas, left, scale, scene, swap, motion)?;
        // 上緣貼齊螢幕：圓角矩形往上多出一個半徑，只露出下面兩個圓角
        self.travel2(&self.clip, "Offset", Vector2 { x: left, y: -radius }, way)?;
        self.travel2(&self.clip, "Size", Vector2 { x: size.x, y: size.y + radius }, way)?;
        self.travel2(&self.clip, "CornerRadius", Vector2 { x: radius, y: radius }, way)?;
        let width = self.painter.rim().0 * scale;
        self.rim.SetStrokeThickness(width)?;
        self.travel2(&self.rim_line, "Offset", Vector2 { x: left + width / 2.0, y: -radius }, way)?;
        self.travel2(&self.rim_line, "Size", Vector2 { x: size.x - width, y: size.y + radius - width / 2.0 }, way)?;
        self.travel2(&self.rim_line, "CornerRadius", Vector2 { x: radius, y: radius }, way)?;
        self.show_glow(scene, size, left, scale, way)?;
        let at = Vector3 { x: ((window_width - pet::SIZE.0 * scale) / 2.0).round(), y: size.y - (TUCK * scale).round(), z: 0.0 };
        self.travel3(&self.pet, "Offset", at, way)?;
        self.show_stack(scene, size, left, scale, way)?;
        self.show_tab(scene.tab, left, scale, motion)?;
        self.mark.show(&self.compositor, scene.mark, left, scale, motion.is_on())?;
        if matches!(swap, Swap::Cross | Swap::Slide(_)) {
            let time = if swap == Swap::Cross { motion::FADE } else { motion::LEAVE };
            self.fade(&self.ghost, was, 0.0, motion.ms(time), 0)?;
        }
        Ok(())
    }

    /// 上一次換頁滑進來的內容現在多清楚了，1 是已經到位。
    fn clearness(&self, motion: &Motion) -> f32 {
        let run = motion.ms(motion::ENTER) as f32;
        self.slid.get().map_or(1.0, |since| motion::ease(since.elapsed().as_secs_f32() * 1000.0 / run))
    }

    /// 動到一半的樣子：只重畫同一張圖，位置都不變。
    pub fn repaint(&self, scene: &Scene, scale: f32) -> Result<()> {
        match &*self.canvas.borrow() {
            Some(canvas) => self.draw(&canvas.surface, scale, |context| self.painter.paint(context, scene, true)),
            None => Ok(()),
        }
    }

    /// 把整張圖分給每一條，並照 `swap` 進場。
    #[allow(clippy::too_many_arguments)]
    fn place(&self, surface: CompositionDrawingSurface, size: Vector2, left: f32, scale: f32, scene: &Scene, swap: Swap, motion: &Motion) -> Result<()> {
        let mut bands = scene.bands();
        if bands.len() > STRIPS {
            bands.truncate(STRIPS);
            bands[STRIPS - 1].1 = scene.h;
        }
        let same = self.canvas.borrow().as_ref().is_some_and(|old| old.bands == bands && old.size == size);
        // 連著換頁時，上一次滑到哪、多清楚了，就從那裡接下去
        let done = self.clearness(motion);
        self.slid.set(matches!(swap, Swap::Slide(_)).then(Instant::now));
        let (away, clear) = if done < 1.0 { (1.0 - done, done) } else { (1.0, 0.0) };
        for (n, strip) in self.content.iter().enumerate() {
            let Some((top, bottom)) = bands.get(n).map(|(top, bottom)| ((top * scale).round(), (bottom * scale).round())) else {
                strip.SetBrush(None)?;
                continue;
            };
            strip.SetBrush(&self.brush(&surface, -top)?)?;
            let bottom = if n + 1 == bands.len() { size.y } else { bottom };
            strip.SetSize(Vector2 { x: size.x, y: bottom - top })?;
            let home = Vector3 { x: left, y: top, z: 0.0 };
            // 第一條是分頁列，換頁時不動
            let moves = n > 0 && scene.fixed > 0.0;
            let (from, delay) = match swap {
                Swap::Nothing if same => continue,
                Swap::Slide(side) if moves => (Vector3 { x: left + side * motion.slide * away * scale, ..home }, 0),
                Swap::Fade if moves && motion.stagger > 0.0 => (Vector3 { y: top + motion.slide / 2.0 * scale, ..home }, motion.delay(n, bands.len())),
                _ => (home, 0),
            };
            let time = match swap {
                Swap::Nothing => 1,
                Swap::Slide(_) if !moves => 1,
                Swap::Slide(_) => motion.ms(motion::ENTER),
                _ if delay > 0 => motion.ms(motion::ENTER),
                _ => motion.ms(motion::FADE),
            };
            let enter = self.compositor.CreateVector3KeyFrameAnimation()?;
            enter.InsertKeyFrame(0.0, from)?;
            enter.InsertKeyFrameWithEasingFunction(1.0, home, &self.easing)?;
            enter.SetDuration(ms(time))?;
            enter.SetDelayTime(ms(delay))?;
            enter.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
            strip.StartAnimation(&HSTRING::from("Offset"), &enter)?;
            let from = match swap {
                Swap::Nothing => 1.0,
                Swap::Slide(_) => clear,
                _ => 0.0,
            };
            self.fade(strip, from, 1.0, time, delay)?;
        }
        *self.canvas.borrow_mut() = Some(Canvas { surface, size, bands });
        Ok(())
    }

    fn fade(&self, visual: &SpriteVisual, from: f32, to: f32, time: i64, delay: i64) -> Result<()> {
        let fade = self.compositor.CreateScalarKeyFrameAnimation()?;
        fade.InsertKeyFrame(0.0, from)?;
        fade.InsertKeyFrame(1.0, to)?;
        fade.SetDuration(ms(time))?;
        fade.SetDelayTime(ms(delay))?;
        fade.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        visual.StartAnimation(&HSTRING::from("Opacity"), &fade)
    }

    /// 折射光跟著玻璃一起伸縮。
    fn show_glow(&self, scene: &Scene, size: Vector2, left: f32, scale: f32, way: Way) -> Result<()> {
        if self.painter.theme != Theme::Liquid {
            return self.glow.SetBrush(None);
        }
        let surface = self.surface(size, scale, |context| unsafe { self.painter.refraction(context, scene) })?;
        let brush = self.brush(&surface, 0.0)?;
        brush.SetStretch(CompositionStretch::Fill)?;
        self.glow.SetBrush(&brush)?;
        self.travel2(&self.glow, "Size", size, way)?;
        self.travel3(&self.glow, "Offset", Vector3 { x: left, y: 0.0, z: 0.0 }, way)
    }

    /// 後面還有提醒時，下緣露出一兩層邊。
    fn show_stack(&self, scene: &Scene, size: Vector2, left: f32, scale: f32, way: Way) -> Result<()> {
        let radius = scene.radius * scale;
        for (n, (visual, clip)) in self.stack.iter().enumerate() {
            let shown = scene.behind > n;
            // 沒有要露出時縮回小島後面
            let (inset, down) = if shown { ((n + 1) as f32 * STACK_INSET * scale, (n + 1) as f32 * STACK_STEP * scale) } else { (0.0, 0.0) };
            let to = Vector2 { x: size.x - 2.0 * inset, y: size.y + down + radius };
            clip.SetCornerRadius(Vector2 { x: radius, y: radius })?;
            self.travel2(visual, "Size", to, way)?;
            self.travel2(clip, "Size", to, way)?;
            visual.SetOffset(Vector3 { x: left + inset, y: -radius, z: 0.0 })?;
            visual.SetOpacity(if shown { 1.0 } else { 0.0 })?;
        }
        Ok(())
    }

    /// 選中的分頁滑到新的位置，途中拉長；剛展開時直接出現。
    fn show_tab(&self, tab: Option<Rect>, left: f32, scale: f32, motion: &Motion) -> Result<()> {
        let Some(at) = tab else { return self.tab.SetOpacity(0.0) };
        let (x, y) = (left + at.x * scale, at.y * scale);
        let size = Vector2 { x: at.w * scale, y: at.h * scale };
        let round = if self.painter.theme == Theme::Liquid { size.y / 2.0 } else { TAB_ROUND * scale };
        self.tab_clip.SetCornerRadius(Vector2 { x: round, y: round })?;
        let old = self.tab_at.replace(x);
        let shown = self.tab.Opacity()? > 0.0;
        self.tab.SetOpacity(1.0)?;
        if shown && old == x {
            return Ok(());
        }
        let (place, widen) = (self.compositor.CreateVector3KeyFrameAnimation()?, self.compositor.CreateVector2KeyFrameAnimation()?);
        for n in 1..=SAMPLES {
            let t = n as f32 / SAMPLES as f32;
            let (lead, trail) = motion::edges(t, motion.stretch);
            let left = if x >= old { trail } else { lead };
            place.InsertKeyFrameWithEasingFunction(t, Vector3 { x: old + (x - old) * left, y, z: 0.0 }, &self.linear)?;
            widen.InsertKeyFrameWithEasingFunction(t, Vector2 { x: size.x + (x - old).abs() * (lead - trail), y: size.y }, &self.linear)?;
        }
        let time = ms(if shown { motion.ms(motion::MOVE) } else { 1 });
        place.SetDuration(time)?;
        widen.SetDuration(time)?;
        self.tab.StartAnimation(&HSTRING::from("Offset"), &place)?;
        self.tab.StartAnimation(&HSTRING::from("Size"), &widen)?;
        self.tab_clip.StartAnimation(&HSTRING::from("Size"), &widen)
    }

    /// 從現在的值出發，中途改變目的地也不會跳。
    fn travel2(&self, on: &impl Interface, property: &str, to: Vector2, way: Way) -> Result<()> {
        let animation = self.compositor.CreateVector2KeyFrameAnimation()?;
        animation.SetVector2Parameter(&HSTRING::from("goal"), to)?;
        self.route(&animation.cast()?, way)?;
        animation.InsertKeyFrameWithEasingFunction(1.0, to, self.arrive(way))?;
        on.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from(property), &animation)
    }

    fn travel3(&self, on: &impl Interface, property: &str, to: Vector3, way: Way) -> Result<()> {
        let animation = self.compositor.CreateVector3KeyFrameAnimation()?;
        animation.SetVector3Parameter(&HSTRING::from("goal"), to)?;
        self.route(&animation.cast()?, way)?;
        animation.InsertKeyFrameWithEasingFunction(1.0, to, self.arrive(way))?;
        on.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from(property), &animation)
    }

    fn arrive(&self, way: Way) -> &CompositionEasingFunction {
        if matches!(way, Way::Spring(_, over) if over > 0.0) { &self.linear } else { &self.easing }
    }

    /// 彈性的曲線要自己取樣；一般的只需要終點。終點放在參數 `goal`：這裡的算式讀不到 `this.FinalValue`。
    fn route(&self, animation: &KeyFrameAnimation, way: Way) -> Result<()> {
        let (Way::Ease(time) | Way::Spring(time, _)) = way;
        animation.SetDuration(ms(time))?;
        let Way::Spring(_, over) = way else { return Ok(()) };
        for n in (1..SAMPLES).filter(|_| over > 0.0) {
            let t = n as f32 / SAMPLES as f32;
            let value = format!("this.StartingValue + (goal - this.StartingValue) * {:.4}", motion::spring(t, over));
            animation.InsertExpressionKeyFrameWithEasingFunction(t, &HSTRING::from(value), &self.linear)?;
        }
        Ok(())
    }

    /// 標出滑鼠所在的按鈕；`solid` 是實色的按鈕，`shrinks` 是按下時縮多少，`left` 是小島在視窗裡的位置（實體像素）。
    pub fn hover(&self, at: Option<(Rect, f32)>, solid: bool, (pressed, shrinks): (bool, bool), left: f32, scale: f32, motion: &Motion) -> Result<()> {
        if let Some((at, radius)) = at {
            let size = Vector2 { x: at.w * scale, y: at.h * scale };
            let place = Vector3 { x: left + at.x * scale, y: at.y * scale, z: 0.0 };
            let old = self.hovered.replace(Some((at, None)));
            // 剛離開隔壁的按鈕就滑過去，否則在新的位置出現
            let close = |old: Rect| {
                let gap = |a: f32, a_len: f32, b: f32, b_len: f32| (b - a - a_len).max(a - b - b_len);
                gap(old.x, old.w, at.x, at.w) <= NEAR && gap(old.y, old.h, at.y, at.h) <= NEAR
            };
            let near = old.is_some_and(|(old, gone)| close(old) && gone.is_none_or(|since| since.elapsed().as_millis() < HOVER_MS as u128));
            let way = Way::Ease(if near && motion.glide > 0.0 { motion.ms(motion.glide as i64) } else { 1 });
            // 只是按下或放開時，讓原本的滑動跑完
            if old.is_none_or(|(old, _)| old != at) {
                self.travel2(&self.hover, "Size", size, way)?;
                self.travel2(&self.hover_clip, "Size", size, way)?;
                self.travel3(&self.hover, "Offset", place, way)?;
            }
            self.hover_clip.SetCornerRadius(Vector2 { x: radius * scale, y: radius * scale })?;
            self.hover.SetCenterPoint(Vector3 { x: size.x / 2.0, y: size.y / 2.0, z: 0.0 })?;
            if let Some((ink, on_solid)) = &self.hover_inks {
                self.hover.SetBrush(if solid { on_solid } else { ink })?;
            }
            let small = if pressed && shrinks { motion::squeezed(at, 1.0, motion) } else { 1.0 };
            let time = motion.ms(if pressed { motion::PRESS } else { motion::RELEASE });
            self.travel3(&self.hover, "Scale", Vector3 { x: small, y: small, z: 1.0 }, Way::Ease(time))?;
        } else if let Some((at, None)) = self.hovered.get() {
            self.hovered.set(Some((at, Some(Instant::now()))));
        }
        let animation = self.compositor.CreateScalarKeyFrameAnimation()?;
        animation.InsertKeyFrame(
            1.0,
            if at.is_none() {
                0.0
            } else if pressed {
                HOVER.1
            } else {
                HOVER.0
            },
        )?;
        // 按下要馬上看得到
        animation.SetDuration(ms(if pressed { 1 } else { motion.ms(HOVER_MS) }))?;
        self.hover.StartAnimation(&HSTRING::from("Opacity"), &animation)
    }

    /// 換了內容，滑過的底色要重新出現，不從舊的位置滑過來。
    pub fn forget_hover(&self) -> Result<()> {
        self.hovered.set(None);
        self.hover.StopAnimation(&HSTRING::from("Opacity"))?;
        self.hover.SetOpacity(0.0)
    }

    /// 倒數線：現在剩 `part`，再過 `rest` 毫秒歸零；`rest` 是 `None` 就停住。
    pub fn countdown(&self, line: Option<(Rect, f32, Option<i64>)>, left: f32, scale: f32) -> Result<()> {
        let size = HSTRING::from("Size");
        self.timer.StopAnimation(&size)?;
        let Some((at, part, rest)) = line else { return self.timer.SetSize(Vector2::default()) };
        let from = Vector2 { x: at.w * part * scale, y: at.h * scale };
        self.timer.SetOffset(Vector3 { x: left + at.x * scale, y: at.y * scale, z: 0.0 })?;
        self.timer.SetSize(from)?;
        let Some(rest) = rest else { return Ok(()) };
        let animation = self.compositor.CreateVector2KeyFrameAnimation()?;
        animation.InsertKeyFrameWithEasingFunction(1.0, Vector2 { x: 0.0, y: from.y }, &self.compositor.CreateLinearEasingFunction()?)?;
        animation.SetDuration(ms(rest.max(1)))?;
        self.timer.StartAnimation(&size, &animation)
    }

    /// 收合一陣子後，把繪圖用的記憶體還給系統。
    pub fn rest(&self) {
        unsafe {
            self.d2d.ClearResources(0);
            if let Ok(context) = self.d3d.GetImmediateContext() {
                context.Flush();
            }
            if let Ok(device) = self.d3d.cast::<IDXGIDevice3>() {
                device.Trim();
            }
        }
    }

    /// 換成 `pose` 的動畫；`None` 就藏起來。影格由合成器播放。
    pub fn pose(&self, pose: Option<(&Pose, &[u8])>, scale: f32) -> Result<()> {
        self.pet.SetIsVisible(pose.is_some())?;
        let Some((pose, image)) = pose else {
            self.strip.SetBrush(None)?;
            return Ok(());
        };
        let cell = Vector2 { x: (pet::SIZE.0 * scale).round(), y: (pet::SIZE.1 * scale).round() };
        let count = pose.clip.ms.len();
        let size = Vector2 { x: cell.x * count as f32, y: cell.y };
        let source = rows(image, &pose.clip)?;
        let sheet = self.surface(size, 1.0, |context| unsafe {
            let bitmap = context.CreateBitmapFromWicBitmap(&source, None)?;
            let (w, h) = (pet::CELL.0 as f32, pet::CELL.1 as f32);
            for n in 0..count {
                let to = Rect { x: n as f32 * cell.x, y: 0.0, w: cell.x, h: cell.y };
                let from = Rect { x: (n as u32 % pet::COLUMNS) as f32 * w, y: (n as u32 / pet::COLUMNS) as f32 * h, w, h };
                // 縮放時會取到鄰格的像素，裁掉才不會出現別格的邊
                context.PushAxisAlignedClip(&area(to), D2D1_ANTIALIAS_MODE_ALIASED);
                context.DrawBitmap(&bitmap, Some(&area(to)), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, Some(&area(from)), None);
                context.PopAxisAlignedClip();
            }
            Ok(())
        })?;
        self.strip.SetBrush(&self.brush(&sheet, 0.0)?)?;
        self.strip.SetSize(size)?;
        self.frame.SetSize(cell)?;
        self.pet.SetCenterPoint(Vector3 { x: cell.x / 2.0, y: 0.0, z: 0.0 })?;
        self.play(&pose.clip.ms, cell.x)?;
        self.sway(pose.swing)?;
        self.seat.SetIsVisible(pose.seat.is_some())?;
        if let Some((left, ink)) = pose.seat {
            let size = Vector2 { x: cell.x, y: ((SEAT.y + SEAT.h + 2.0) * scale).ceil() };
            let seat = self.surface(size, scale, |context| self.painter.seat(context, left, ink))?;
            self.seat.SetBrush(&self.brush(&seat, 0.0)?)?;
            self.seat.SetSize(size)?;
        }
        Ok(())
    }

    fn play(&self, frames: &[u32], width: f32) -> Result<()> {
        // 換格要瞬間完成：每格結束前一刻還停在原位，下一刻就到下一格
        const INSTANT: f32 = 0.0001;
        let total: u32 = frames.iter().sum();
        let animation = self.compositor.CreateVector3KeyFrameAnimation()?;
        let linear = self.compositor.CreateLinearEasingFunction()?;
        let mut end = 0;
        for (n, length) in frames.iter().enumerate() {
            let at = Vector3 { x: -(n as f32) * width, y: 0.0, z: 0.0 };
            animation.InsertKeyFrameWithEasingFunction(end as f32 / total as f32, at, &linear)?;
            end += length;
            animation.InsertKeyFrameWithEasingFunction(if end == total { 1.0 } else { end as f32 / total as f32 - INSTANT }, at, &linear)?;
        }
        animation.SetDuration(ms(total.into()))?;
        animation.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        self.strip.StartAnimation(&HSTRING::from("Offset"), &animation)
    }

    fn sway(&self, (degrees, time): (f32, i64)) -> Result<()> {
        let animation = self.compositor.CreateScalarKeyFrameAnimation()?;
        let ease = self.compositor.CreateCubicBezierEasingFunction(Vector2 { x: 0.37, y: 0.0 }, Vector2 { x: 0.63, y: 1.0 })?;
        for (at, side) in [(0.0, -1.0), (0.5, 1.0), (1.0, -1.0)] {
            animation.InsertKeyFrameWithEasingFunction(at, side * degrees, &ease)?;
        }
        animation.SetDuration(ms(time))?;
        animation.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        self.pet.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &animation)
    }

    /// 光掃過還沒讀到的地方。`scene` 是最後的樣子，不含正在淡出的，不然光會留在新的內容上。
    /// 動態關掉時只留灰色區塊。
    pub fn sweep(&self, scene: &Scene, left: f32, scale: f32, moves: bool) -> Result<()> {
        self.shimmer.show(&self.compositor, scene, left, scale, self.painter.theme, moves)
    }

    /// 滑鼠經過時變淡，才看得到後面。
    pub fn fade_pet(&self, opacity: f32) -> Result<()> {
        let animation = self.compositor.CreateScalarKeyFrameAnimation()?;
        animation.InsertKeyFrame(1.0, opacity)?;
        animation.SetDuration(ms(motion::FADE))?;
        self.pet.StartAnimation(&HSTRING::from("Opacity"), &animation)
    }

    fn surface(&self, size: Vector2, scale: f32, paint: impl FnOnce(&ID2D1DeviceContext) -> Result<()>) -> Result<CompositionDrawingSurface> {
        let surface = self.graphics.CreateDrawingSurface(
            Size { Width: size.x, Height: size.y },
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )?;
        self.draw(&surface, scale, paint)?;
        Ok(surface)
    }

    fn draw(&self, surface: &CompositionDrawingSurface, scale: f32, paint: impl FnOnce(&ID2D1DeviceContext) -> Result<()>) -> Result<()> {
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        unsafe {
            let mut at = POINT::default();
            let context: ID2D1DeviceContext = interop.BeginDraw(None, &mut at)?;
            // 縮放放在轉換矩陣而不是 DPI，文字位置才不會隨圖集位置抖動
            context.SetDpi(96.0, 96.0);
            context.SetTransform(&Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: at.x as f32, m32: at.y as f32 });
            context.Clear(Some(&D2D1_COLOR_F::default()));
            let drawn = paint(&context);
            interop.EndDraw()?;
            drawn
        }
    }

    /// 從這張圖的 `down` 開始露出來。
    fn brush(&self, surface: &CompositionDrawingSurface, down: f32) -> Result<CompositionSurfaceBrush> {
        let brush = self.compositor.CreateSurfaceBrushWithSurface(surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        // 預設會置中
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        brush.SetOffset(Vector2 { x: 0.0, y: down })?;
        Ok(brush)
    }
}

/// 載入圈，畫完變成勾。
struct MarkShape {
    visual: ShapeVisual,
    ring: CompositionSpriteShape,
    circle: CompositionEllipseGeometry,
    /// 勾的兩筆。
    legs: [(CompositionSpriteShape, CompositionLineGeometry); 2],
    /// 目前畫的、小島的左邊界，和有沒有動態。
    shown: Cell<Option<(Rect, scene::Mark, f32, bool)>>,
}

impl MarkShape {
    /// 都以 20×20 的格子為準，再放大到實際大小。
    const GRID: f32 = 20.0;
    const LINES: [((f32, f32), (f32, f32)); 2] = [((5.8, 10.4), (8.8, 13.3)), ((8.8, 13.3), (14.4, 7.2))];

    fn new(c: &Compositor) -> Result<Self> {
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(Vector2 { x: Self::GRID, y: Self::GRID })?;
        visual.SetOpacity(0.0)?;
        let middle = Vector2 { x: Self::GRID / 2.0, y: Self::GRID / 2.0 };
        let circle = c.CreateEllipseGeometry()?;
        circle.SetCenter(middle)?;
        circle.SetRadius(Vector2 { x: 8.5, y: 8.5 })?;
        let ring = c.CreateSpriteShapeWithGeometry(&circle)?;
        ring.SetCenterPoint(middle)?;
        let line = |((x1, y1), (x2, y2)): ((f32, f32), (f32, f32))| -> Result<_> {
            let line = c.CreateLineGeometry()?;
            line.SetStart(Vector2 { x: x1, y: y1 })?;
            line.SetEnd(Vector2 { x: x2, y: y2 })?;
            line.SetTrimEnd(0.0)?;
            Ok((c.CreateSpriteShapeWithGeometry(&line)?, line))
        };
        let legs = [line(Self::LINES[0])?, line(Self::LINES[1])?];
        for shape in [&ring, &legs[0].0, &legs[1].0] {
            shape.SetStrokeThickness(1.8)?;
            shape.SetStrokeStartCap(CompositionStrokeCap::Round)?;
            shape.SetStrokeEndCap(CompositionStrokeCap::Round)?;
            visual.Shapes()?.Append(shape)?;
        }
        Ok(Self { visual, ring, circle, legs, shown: Cell::new(None) })
    }

    fn set_brush(&self, brush: &CompositionBrush) -> Result<()> {
        [&self.ring, &self.legs[0].0, &self.legs[1].0].into_iter().try_for_each(|shape| shape.SetStrokeBrush(brush))
    }

    fn show(&self, c: &Compositor, mark: Option<(Rect, scene::Mark)>, left: f32, scale: f32, moves: bool) -> Result<()> {
        let turn = HSTRING::from("RotationAngleInDegrees");
        // 轉圈是無限循環的動畫，看不見時也會繼續跑
        if !moves || !matches!(mark, Some((_, scene::Mark::Busy))) {
            self.ring.StopAnimation(&turn)?;
        }
        // 數字滾動時每一格都會來一次，同一個圖示不可以從頭再畫
        let new = mark.map(|(at, mark)| (at, mark, left, moves));
        if self.shown.replace(new) == new {
            return Ok(());
        }
        let Some((at, mark)) = mark else { return self.visual.SetOpacity(0.0) };
        let zoom = at.w * scale / Self::GRID;
        self.visual.SetScale(Vector3 { x: zoom, y: zoom, z: 1.0 })?;
        self.visual.SetOffset(Vector3 { x: left + at.x * scale, y: at.y * scale, z: 0.0 })?;
        self.visual.SetOpacity(1.0)?;
        let trim = HSTRING::from("TrimEnd");
        let linear = c.CreateLinearEasingFunction()?;
        let draw = |to: f32, time: i64, wait: i64| -> Result<_> {
            let animation = c.CreateScalarKeyFrameAnimation()?;
            animation.InsertKeyFrame(1.0, to)?;
            animation.SetDuration(ms(time))?;
            animation.SetDelayTime(ms(wait))?;
            Ok(animation)
        };
        match mark {
            scene::Mark::Busy => {
                self.circle.StopAnimation(&trim)?;
                self.circle.SetTrimEnd(0.7)?;
                for (_, line) in &self.legs {
                    line.StopAnimation(&trim)?;
                    line.SetTrimEnd(0.0)?;
                }
                if !moves {
                    return Ok(());
                }
                let spin = c.CreateScalarKeyFrameAnimation()?;
                spin.InsertKeyFrameWithEasingFunction(0.0, 0.0, &linear)?;
                spin.InsertKeyFrameWithEasingFunction(1.0, 360.0, &linear)?;
                spin.SetDuration(ms(900))?;
                spin.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
                self.ring.StartAnimation(&turn, &spin)
            }
            scene::Mark::Done if !moves => {
                self.circle.StopAnimation(&trim)?;
                self.circle.SetTrimEnd(1.0)?;
                self.legs.iter().try_for_each(|(_, line)| line.StopAnimation(&trim).and_then(|()| line.SetTrimEnd(1.0)))
            }
            scene::Mark::Done => {
                self.circle.StartAnimation(&trim, &draw(1.0, 160, 0)?)?;
                self.legs[0].1.StartAnimation(&trim, &draw(1.0, 90, 120)?)?;
                self.legs[1].1.StartAnimation(&trim, &draw(1.0, 150, 210)?)
            }
        }
    }
}

/// 還沒讀到的地方，光由左往右掃過去，看得出還在讀。
struct Shimmer {
    visual: ShapeVisual,
    /// 目前掃的是哪些地方，和小島的左邊界。
    shown: RefCell<(Vec<Rect>, f32)>,
}

impl Shimmer {
    /// 掃一次要多久，包含停頓。
    const TIME: i64 = 1300;
    /// 光的寬，單位是每一塊的寬。
    const LIGHT: f32 = 0.6;

    fn new(c: &Compositor) -> Result<Self> {
        let visual = c.CreateShapeVisual()?;
        visual.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        Ok(Self { visual, shown: RefCell::default() })
    }

    fn show(&self, c: &Compositor, scene: &Scene, left: f32, scale: f32, theme: Theme, moves: bool) -> Result<()> {
        let places: Vec<_> = scene.items.iter().filter(|item| moves && matches!(item, Item::Fill { ink: Ink::Skeleton, .. })).map(Item::at).collect();
        if *self.shown.borrow() == (places.clone(), left) {
            return Ok(());
        }
        // 循環的動畫看不見時也會繼續跑，沒有東西要掃就整個拿掉
        self.visual.Shapes()?.Clear()?;
        for at in &places {
            let shape = c.CreateRoundedRectangleGeometry()?;
            shape.SetSize(Vector2 { x: at.w * scale, y: at.h * scale })?;
            shape.SetOffset(Vector2 { x: left + at.x * scale, y: at.y * scale })?;
            let round = (at.h / 2.0).min(4.0) * scale;
            shape.SetCornerRadius(Vector2 { x: round, y: round })?;
            let sprite = c.CreateSpriteShapeWithGeometry(&shape)?;
            sprite.SetFillBrush(&Self::light(c, theme)?)?;
            self.visual.Shapes()?.Append(&sprite)?;
        }
        if !places.is_empty() {
            // 換頁的內容滑到定位後才出現
            let fade = c.CreateScalarKeyFrameAnimation()?;
            fade.InsertKeyFrame(0.0, 0.0)?;
            fade.InsertKeyFrame(1.0, 1.0)?;
            fade.SetDuration(ms(motion::FADE))?;
            fade.SetDelayTime(ms(motion::ENTER))?;
            fade.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
            self.visual.StartAnimation(&HSTRING::from("Opacity"), &fade)?;
        }
        *self.shown.borrow_mut() = (places, left);
        Ok(())
    }

    fn light(c: &Compositor, theme: Theme) -> Result<CompositionBrush> {
        let bright = matches!(theme, Theme::Light | Theme::Liquid);
        let white = |a| Color { A: a, R: 255, G: 255, B: 255 };
        let brush = c.CreateLinearGradientBrush()?;
        brush.SetStartPoint(Vector2 { x: 0.0, y: 0.0 })?;
        brush.SetEndPoint(Vector2 { x: 1.0, y: 0.0 })?;
        let linear = c.CreateLinearEasingFunction()?;
        for (n, alpha) in [0, if bright { 210 } else { 90 }, 0].into_iter().enumerate() {
            let stop = c.CreateColorGradientStopWithOffsetAndColor(0.0, white(alpha))?;
            let from = -Self::LIGHT + Self::LIGHT * n as f32 / 2.0;
            let sweep = c.CreateScalarKeyFrameAnimation()?;
            sweep.InsertKeyFrameWithEasingFunction(0.0, from, &linear)?;
            sweep.InsertKeyFrameWithEasingFunction(0.8, from + 1.0 + Self::LIGHT, &linear)?;
            sweep.InsertKeyFrameWithEasingFunction(1.0, from + 1.0 + Self::LIGHT, &linear)?;
            sweep.SetDuration(ms(Self::TIME))?;
            sweep.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            stop.StartAnimation(&HSTRING::from("Offset"), &sweep)?;
            brush.ColorStops()?.Append(&stop)?;
        }
        brush.cast()
    }
}

impl Drop for Renderer {
    /// 一個視窗只能有一個 target；明確關掉，重建時才不會撞在一起。
    fn drop(&mut self) {
        let _ = self.target.Close();
    }
}

impl Painter {
    fn new(theme: Theme) -> Result<Self> {
        let factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let tabular = unsafe { dwrite.CreateTypography()? };
        unsafe { tabular.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })? };
        Ok(Self { theme, factory, dwrite, tabular })
    }

    /// 邊線的粗細和顏色。
    fn rim(&self) -> (f32, D2D1_COLOR_F) {
        if self.theme == Theme::Liquid { (2.0, WHITE) } else { (1.0, self.color(Ink::Track)) }
    }

    /// `live`：折射光、邊線、分頁底色和載入圈由合成器另外畫，這裡就不畫。
    fn paint(&self, context: &ID2D1DeviceContext, scene: &Scene, live: bool) -> Result<()> {
        unsafe {
            let brush = context.CreateSolidColorBrush(&self.color(Ink::Track), None)?;
            let liquid = self.theme == Theme::Liquid;
            let mut home = Matrix3x2::default();
            context.GetTransform(&mut home);
            if !live {
                if liquid {
                    self.refraction(context, scene)?;
                }
                let (width, color) = self.rim();
                let edge = Rect { x: width / 2.0, y: -scene.radius, w: scene.w - width, h: scene.h + scene.radius - width / 2.0 };
                brush.SetColor(&color);
                context.DrawRoundedRectangle(&rounded(edge, scene.radius), &brush, width, None);
                if let Some(at) = scene.tab {
                    brush.SetColor(&self.color(Ink::Chosen));
                    context.FillRoundedRectangle(&rounded(at, if liquid { at.h / 2.0 } else { TAB_ROUND }), &brush);
                }
                if let Some((at, mark)) = scene.mark {
                    self.ring(context, &brush, at, 2.0, if mark == scene::Mark::Busy { 0.7 } else { 1.0 }, Ink::Text)?;
                }
            }
            for (n, item) in scene.items.iter().enumerate() {
                if let Some((view, _)) = scene.clip.filter(|(_, first)| *first == n) {
                    context.PushAxisAlignedClip(&area(view), D2D1_ANTIALIAS_MODE_ALIASED);
                }
                let lift = scene.lifts.iter().find(|lift| lift.holds(item.at()));
                if let Some(lift) = lift {
                    context.SetTransform(&lifted(&home, lift));
                }
                brush.SetOpacity(scene.alphas.get(n).copied().unwrap_or(1.0));
                match item {
                    Item::Switch { at, on } => {
                        // 圓鈕過了中線就換色；慢慢變的話，中途會和底色一樣
                        let knob = if *on > 0.5 { Ink::OnPrimary } else { Ink::Knob };
                        let track = blend(self.color(Ink::Off), self.color(Ink::Primary), on.clamp(0.0, 1.0));
                        for (at, color) in [(*at, track), (scene::knob(*at, *on), self.color(knob))] {
                            brush.SetColor(&color);
                            context.FillRoundedRectangle(&rounded(at, at.h / 2.0), &brush);
                        }
                    }
                    Item::Bar { at, part, ink } => {
                        for (at, ink) in [(Some(*at), Ink::Track), (scene::filled(*at, *part), *ink)] {
                            let Some(at) = at else { continue };
                            brush.SetColor(&self.color(ink));
                            context.FillRoundedRectangle(&rounded(at, at.h / 2.0), &brush);
                        }
                    }
                    Item::Fill { at, radius, ink } => {
                        // 液態玻璃的按鈕是膠囊
                        let capsule = liquid && matches!(ink, Ink::Button | Ink::Primary | Ink::Groove | Ink::Thumb);
                        let shape = rounded(*at, if capsule { at.h / 2.0 } else { *radius });
                        brush.SetColor(&self.color(*ink));
                        context.FillRoundedRectangle(&shape, &brush);
                        if ink.has_edge() {
                            // 線畫在裡面，不然會糊成兩排像素
                            let inner = Rect { x: at.x + 0.5, y: at.y + 0.5, w: at.w - 1.0, h: at.h - 1.0 };
                            brush.SetColor(&self.color(Ink::Edge));
                            context.DrawRoundedRectangle(&rounded(inner, if capsule { inner.h / 2.0 } else { radius - 0.5 }), &brush, 1.0, None);
                        }
                    }
                    Item::Ring { at, width, part, ink } => self.ring(context, &brush, *at, *width, *part, *ink)?,
                    Item::Text { at, text, size, bold, ink, align } => {
                        brush.SetColor(&self.color(*ink));
                        self.text(context, &brush, *at, text, w!("Segoe UI"), *size, *bold, *align)?;
                    }
                    Item::Code { at, text, size, ink } => {
                        brush.SetColor(&self.color(*ink));
                        self.text(context, &brush, *at, text, w!("Consolas"), *size, false, Align::Left)?;
                    }
                }
                if lift.is_some() {
                    context.SetTransform(&home);
                }
            }
            if scene.clip.is_some_and(|(_, first)| first < scene.items.len()) {
                context.PopAxisAlignedClip();
            }
        }
        Ok(())
    }

    /// 液態玻璃的邊緣：左邊透青、右邊和下緣透紫，上半部有一片柔光。
    unsafe fn refraction(&self, context: &ID2D1DeviceContext, scene: &Scene) -> Result<()> {
        const CYAN: u32 = 0x58C4D4;
        const VIOLET: u32 = 0x8E78E8;
        const EDGE: f32 = 26.0;
        let (w, h) = (scene.w, scene.h);
        let edge = EDGE.min(h / 2.0);
        let at = |x, y, w, h| Rect { x, y, w, h };
        let strips = [
            (at(0.0, 0.0, w, h * 0.55), 0xFFFFFF, 0.45, (0.0, 0.0), (0.0, h * 0.55)),
            (at(0.0, 0.0, edge, h), CYAN, 0.5, (0.0, 0.0), (edge, 0.0)),
            (at(w - edge, 0.0, edge, h), VIOLET, 0.5, (w, 0.0), (w - edge, 0.0)),
            (at(0.0, h - edge, w, edge), VIOLET, 0.38, (0.0, h), (0.0, h - edge)),
        ];
        for (place, rgb, alpha, from, to) in strips {
            let stop = |position, a| D2D1_GRADIENT_STOP { position, color: rgba(rgb, a) };
            unsafe {
                let stops = context.CreateGradientStopCollection(
                    &[stop(0.0, alpha), stop(0.4, alpha * 0.35), stop(1.0, 0.0)],
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_BUFFER_PRECISION_8BPC_UNORM,
                    D2D1_EXTEND_MODE_CLAMP,
                    D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
                )?;
                let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: from.0, y: from.1 }, endPoint: Vector2 { x: to.0, y: to.1 } };
                let brush = context.CreateLinearGradientBrush(&ends, None, &stops)?;
                context.FillRectangle(&area(place), &brush);
            }
        }
        Ok(())
    }

    /// 兩條繩子和座板；座板像進度條，填到剩餘額度。
    fn seat(&self, context: &ID2D1DeviceContext, left: u8, ink: Ink) -> Result<()> {
        unsafe {
            let brush = context.CreateSolidColorBrush(&self.color(Ink::Glass), None)?;
            let ropes = [SEAT.x + 6.0, SEAT.x + SEAT.w - 6.0];
            for (ink, width) in [(Ink::Glass, 4.0), (Ink::Text, 1.6)] {
                brush.SetColor(&D2D1_COLOR_F { a: 1.0, ..self.color(ink) });
                for x in ropes {
                    context.DrawLine(Vector2 { x, y: 0.0 }, Vector2 { x, y: SEAT.y }, &brush, width, None);
                }
            }
            brush.SetColor(&D2D1_COLOR_F { a: 1.0, ..self.color(Ink::Glass) });
            context.FillRoundedRectangle(&rounded(SEAT, SEAT.h / 2.0), &brush);
            let bar = Rect { x: SEAT.x + 2.0, y: SEAT.y + 2.0, w: SEAT.w - 4.0, h: SEAT.h - 4.0 };
            for (w, ink) in [(bar.w, Ink::Track), ((bar.w * f32::from(left) / 100.0).max(bar.h), ink)] {
                brush.SetColor(&self.color(ink));
                context.FillRoundedRectangle(&rounded(Rect { w, ..bar }, bar.h / 2.0), &brush);
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn text(
        &self,
        context: &ID2D1DeviceContext,
        brush: &ID2D1SolidColorBrush,
        at: Rect,
        text: &str,
        font: PCWSTR,
        size: f32,
        bold: bool,
        align: Align,
    ) -> Result<()> {
        unsafe {
            let weight = if bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
            // 中文由 DirectWrite 依 zh-TW 自動換成微軟正黑體
            let format = self.dwrite.CreateTextFormat(font, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("zh-TW"))?;
            format.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            // 行高照字級算：讓 DirectWrite 照字型算時，有沒有中文會差一兩個像素，同一排就高低不齊
            format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, size * LINE_HEIGHT, size * BASELINE)?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let dots = self.dwrite.CreateEllipsisTrimmingSign(&format)?;
            format.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
            let units: Vec<u16> = text.encode_utf16().collect();
            let layout = self.dwrite.CreateTextLayout(&units, &format, at.w, at.h)?;
            // Segoe UI 粗體預設的數字寬窄不一，數字一變就會左右跳
            layout.SetTypography(&self.tabular, DWRITE_TEXT_RANGE { startPosition: 0, length: units.len() as u32 })?;
            context.DrawTextLayout(Vector2 { x: at.x, y: at.y }, &layout, brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
            Ok(())
        }
    }

    fn color(&self, ink: Ink) -> D2D1_COLOR_F {
        let (rgb, a) = self.theme.ink(ink);
        rgba(rgb, a)
    }

    unsafe fn ring(&self, context: &ID2D1DeviceContext, brush: &ID2D1SolidColorBrush, at: Rect, width: f32, part: f32, ink: Ink) -> Result<()> {
        unsafe {
            let (x, y, r) = (at.x + at.w / 2.0, at.y + at.h / 2.0, (at.w - width) / 2.0);
            brush.SetColor(&self.color(Ink::Track));
            let whole = D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: r, radiusY: r };
            context.DrawEllipse(&whole, brush, width, None);
            brush.SetColor(&self.color(ink));
            if part >= 0.999 {
                context.DrawEllipse(&whole, brush, width, None);
            } else if part > 0.0 {
                let angle = part * std::f32::consts::TAU;
                let path = self.factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(Vector2 { x, y: y - r }, D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: Vector2 { x: x + r * angle.sin(), y: y - r * angle.cos() },
                    size: D2D_SIZE_F { width: r, height: r },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: if part > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                context.DrawGeometry(&path, brush, width, None);
            }
            Ok(())
        }
    }
}

pub fn decode(image: &[u8]) -> Result<(IWICImagingFactory, IWICBitmapSource)> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        if image.get(8..12) == Some(b"WEBP") {
            // WebP 自己解：系統的解碼器要另外從市集安裝，不是每台都有
            let (width, height, pixels) = webp(image).map_err(|error| Error::new(WINCODEC_ERR_BADIMAGE, error.to_string()))?;
            let bitmap = wic.CreateBitmapFromMemory(width, height, &GUID_WICPixelFormat32bppRGBA, width * 4, &pixels)?;
            return Ok((wic, bitmap.cast()?));
        }
        // 串流不會複製內容，用完之前 image 都要在
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(image)?;
        let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        Ok((wic, frame.cast()?))
    }
}

fn webp(image: &[u8]) -> std::result::Result<(u32, u32, Vec<u8>), image_webp::DecodingError> {
    let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(image))?;
    decoder.set_memory_limit(WEBP_MEMORY);
    let (width, height) = decoder.dimensions();
    let mut pixels = vec![0; decoder.output_buffer_size().filter(|size| *size <= WEBP_MEMORY).ok_or(image_webp::DecodingError::ImageTooLarge)?];
    decoder.read_image(&mut pixels)?;
    if !decoder.has_alpha() {
        pixels = pixels.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    }
    Ok((width, height, pixels))
}

pub fn image_size(image: &[u8]) -> Result<(u32, u32)> {
    let (_, source) = decode(image)?;
    let (mut width, mut height) = (0, 0);
    unsafe { source.GetSize(&mut width, &mut height)? };
    Ok((width, height))
}

/// 只解出這段動畫用到的那幾列。
fn rows(image: &[u8], clip: &Clip) -> Result<IWICBitmap> {
    let (wic, frame) = decode(image)?;
    unsafe {
        let converted = wic.CreateFormatConverter()?;
        converted.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let part = wic.CreateBitmapClipper()?;
        let place =
            WICRect { X: 0, Y: (clip.row * pet::CELL.1) as i32, Width: (pet::CELL.0 * pet::COLUMNS) as i32, Height: (clip.rows() * pet::CELL.1) as i32 };
        part.Initialize(&converted, &place)?;
        wic.CreateBitmapFromSource(&part, WICBitmapCacheOnLoad)
    }
}

fn rgba(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let [_, r, g, b] = rgb.to_be_bytes().map(|v| f32::from(v) / 255.0);
    D2D1_COLOR_F { r, g, b, a }
}

fn blend(from: D2D1_COLOR_F, to: D2D1_COLOR_F, part: f32) -> D2D1_COLOR_F {
    let mix = |from: f32, to: f32| from + (to - from) * part;
    D2D1_COLOR_F { r: mix(from.r, to.r), g: mix(from.g, to.g), b: mix(from.b, to.b), a: mix(from.a, to.a) }
}

/// 在原本的轉換上，再以那塊地方的中心縮放並往右移。
fn lifted(home: &Matrix3x2, lift: &Lift) -> Matrix3x2 {
    let (x, y) = (lift.at.x + lift.at.w / 2.0, lift.at.y + lift.at.h / 2.0);
    let (dx, dy) = (x * (1.0 - lift.scale) + lift.dx, y * (1.0 - lift.scale));
    Matrix3x2 { m11: home.m11 * lift.scale, m22: home.m22 * lift.scale, m31: home.m31 + home.m11 * dx, m32: home.m32 + home.m22 * dy, ..*home }
}

fn area(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h }
}

fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT { rect: area(r), radiusX: radius, radiusY: radius }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ebbisle::alerts::{About, Alert};
    use ebbisle::approvals::{Choice, Stage};
    use ebbisle::checkup::Check;
    use ebbisle::clock::Clock;
    use ebbisle::scene::{Data, Page, Section, panel, pill, toast, waiting};
    use ebbisle::settings::Pill;
    use windows::Win32::Graphics::Direct2D::Common::{D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
        D2D1_MAP_OPTIONS_READ,
    };
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

    fn sample() -> Data {
        let all: serde_json::Value = serde_json::from_str(include_str!("../../examples/sample.json")).unwrap();
        let part = |name: &str| all[name].clone();
        Data {
            usage: serde_json::from_value(part("usage")).unwrap(),
            sessions: serde_json::from_value(part("sessions")).unwrap(),
            accounts: serde_json::from_value(part("accounts")).unwrap(),
            launchpad: serde_json::from_value(part("launchpad")).unwrap(),
            ..Default::default()
        }
    }

    impl Painter {
        fn width(&self, text: &str, size: f32, bold: bool) -> f32 {
            let weight = if bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
            let units: Vec<u16> = text.encode_utf16().collect();
            let mut metrics = Default::default();
            unsafe {
                let format = self
                    .dwrite
                    .CreateTextFormat(w!("Segoe UI"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("zh-TW"))
                    .unwrap();
                self.dwrite.CreateTextLayout(&units, &format, 9999.0, 99.0).unwrap().GetMetrics(&mut metrics).unwrap();
            }
            metrics.widthIncludingTrailingWhitespace
        }
    }

    /// 在記憶體裡畫一次，回傳 BGRA 像素。
    fn pixels(painter: &Painter, scene: &Scene, scale: f32) -> (usize, usize, Vec<u8>) {
        let (w, h) = ((scene.w * scale) as u32, (scene.h * scale) as u32);
        unsafe {
            let device = painter.factory.CreateDevice(&d3d_device().unwrap().cast::<IDXGIDevice>().unwrap()).unwrap();
            let context = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE).unwrap();
            let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
            let bitmap = |options| {
                let properties = D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, bitmapOptions: options, ..Default::default() };
                context.CreateBitmap(D2D_SIZE_U { width: w, height: h }, None, 0, &properties).unwrap()
            };
            let canvas = bitmap(D2D1_BITMAP_OPTIONS_TARGET);
            context.SetTarget(&canvas);
            context.BeginDraw();
            context.SetTransform(&Matrix3x2 { m11: scale, m22: scale, ..Default::default() });
            context.Clear(Some(&painter.color(Ink::Glass)));
            painter.paint(&context, scene, false).unwrap();
            context.EndDraw(None, None).unwrap();
            let copy = bitmap(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW);
            copy.CopyFromBitmap(None, &canvas, None).unwrap();
            let map = copy.Map(D2D1_MAP_OPTIONS_READ).unwrap();
            let rows = (0..h).flat_map(|y| std::slice::from_raw_parts(map.bits.add((y * map.pitch) as usize), w as usize * 4)).copied().collect();
            let _ = copy.Unmap();
            (w as usize, h as usize, rows)
        }
    }

    /// 設定 EBBISLE_PICTURES 就把每一張存成 BMP，可以直接看。
    fn save(name: &str, w: usize, h: usize, pixels: &[u8]) {
        let Some(folder) = std::env::var_os("EBBISLE_PICTURES").filter(|f| !f.is_empty()) else { return };
        let mut file = b"BM".to_vec();
        for value in [54 + pixels.len() as u32, 0, 54, 40, w as u32, (h as u32).wrapping_neg(), 0x0020_0001, 0, 0, 0, 0, 0, 0] {
            file.extend(value.to_le_bytes());
        }
        file.extend(pixels);
        std::fs::write(std::path::Path::new(&folder).join(format!("{name}.bmp")), file).unwrap();
    }

    /// 估計的字寬不能比實際的小，否則行尾會被截掉，看不到指令的最後一段。
    #[test]
    fn no_command_is_cut_off_at_the_end_of_a_line() {
        let painter = Painter::new(Theme::Dark).unwrap();
        let mut data = sample();
        data.sessions.approvals = serde_json::from_str(include_str!("../../examples/requests.json")).unwrap();
        for part in ["W", "m ", "中", "あ", "가", "é", "Ŵ", "—", "…", "→", "✓", "😀", "👩‍💻", "🇹🇼", "⸻", "ﷺ", "﷽", "𒐫", "𒈙", "𝕎", "꧅", "௵", "ⓐ", "㊙", "Ꙭ"]
        {
            data.sessions.approvals.requests.get_mut("r1").unwrap().text = format!("{part}x").repeat(200);
            let scene = panel(Page::Work, &data, &Clock { now: 1_798_179_600, offset: 0 }, f32::MAX);
            for item in &scene.items {
                let Item::Code { at, text, size, .. } = item else { continue };
                let units: Vec<u16> = text.encode_utf16().collect();
                let mut metrics = Default::default();
                unsafe {
                    let format = painter
                        .dwrite
                        .CreateTextFormat(
                            w!("Consolas"),
                            None,
                            DWRITE_FONT_WEIGHT_NORMAL,
                            DWRITE_FONT_STYLE_NORMAL,
                            DWRITE_FONT_STRETCH_NORMAL,
                            *size,
                            w!("zh-TW"),
                        )
                        .unwrap();
                    painter.dwrite.CreateTextLayout(&units, &format, 9999.0, 99.0).unwrap().GetMetrics(&mut metrics).unwrap();
                }
                assert!(metrics.widthIncludingTrailingWhitespace <= at.w, "「{part}」那行實際寬 {}，只有 {}", metrics.widthIncludingTrailingWhitespace, at.w);
            }
        }
    }

    #[test]
    fn reads_png_and_webp() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let mut picture = Vec::new();
        image_webp::WebPEncoder::new(&mut picture).encode(&[9; 6 * 5 * 4], 6, 5, image_webp::ColorType::Rgba8).unwrap();
        assert_eq!(image_size(&picture).unwrap(), (6, 5));
        assert_eq!(image_size(include_bytes!("../../assets/pets/captain/spritesheet.png")).unwrap(), (1536, 5408));
        assert!(image_size(&picture[..20]).is_err() && image_size(b"oops").is_err());
    }

    #[test]
    fn draws_every_page_in_every_theme() {
        let (data, clock) = (sample(), Clock { now: 1_798_179_600, offset: 8 * 3600 });
        for theme in [Theme::Dark, Theme::Light, Theme::Liquid, Theme::Black] {
            let painter = Painter::new(theme).unwrap();
            let mut scenes: Vec<_> = [Page::Usage, Page::Work, Page::Launch, Page::System, Page::Trend, Page::Activity, Page::Settings]
                .map(|p| (format!("{p:?}"), panel(p, &data, &clock, f32::MAX)))
                .into();
            scenes.push(("Short".into(), panel(Page::Settings, &data, &clock, 420.0)));
            for section in [Section::Look, Section::Alerts, Section::Accounts] {
                let mut data = data.clone();
                data.touch.section = section;
                data.screens = (0..3).map(|n| ebbisle::place::Screen { id: n.to_string(), main: n == 1, ..Default::default() }).collect();
                data.pets = [("captain", "船長阿浮"), ("sage", "Sage")].map(|(id, name)| (id.into(), name.into())).into();
                scenes.push((format!("Settings{section:?}"), panel(Page::Settings, &data, &clock, f32::MAX)));
            }
            let mut checked = data.clone();
            checked.touch.check = true;
            checked.checkup.checks = vec![
                Check::good("WSL", "Ubuntu"),
                Check::bad("Codex 的提醒", "設定檔裡的 disableAllHooks 把提醒關掉了，請改成 false 或刪掉那一行。".repeat(3), true),
                Check {
                    name: "Antigravity alerts".into(),
                    detail: "Nothing heard in the last 7 days. Use it once, then check again".repeat(3),
                    ..Default::default()
                },
            ];
            let mut extra = sample();
            extra.touch.month = true;
            scenes.push(("Month".into(), panel(Page::Trend, &extra, &clock, f32::MAX)));
            let week = extra.usage.providers[0].windows[1].clone();
            let error = Some("查額外額度的指令失敗：401".to_string());
            extra.usage.providers[0].windows.push(ebbisle::usage::Window { label: "Fable 每週".into(), model: Some("Fable".into()), error, ..week });
            scenes.push(("Extra".into(), panel(Page::Usage, &extra, &clock, f32::MAX)));
            extra.touch.help = Some(ebbisle::scene::Topic::Limits);
            scenes.push(("Limits".into(), panel(Page::Settings, &extra, &clock, f32::MAX)));
            let list = [
                ("Claude Code 在等你回覆", "用量收集器，已等 2 小時"),
                ("Codex 做完了", "元件庫重構，花了 12 分鐘"),
                ("Claude 5 小時額度剩 18%", "約 14:59 用完，16:20 重置"),
            ];
            let about = Some(About::Missed(list.map(|(title, body)| (title.into(), body.into())).into()));
            scenes.push((
                "Missed".into(),
                toast(&Alert { title: "勿擾時有 3 則提醒".into(), body: String::new(), about, mood: None }, &data, clock.now, f32::MAX),
            ));
            scenes.push(("Checkup".into(), panel(Page::Settings, &checked, &clock, f32::MAX)));
            scenes.push(("Pill".into(), pill(&data, Pill::Tightest, &clock)));
            let mut asking = data.clone();
            asking.settings.shortcuts =
                ["VS Code", "測試站", "跑測試"].map(|name| ebbisle::launch::Shortcut { name: name.into(), ..Default::default() }).into();
            scenes.push(("Shortcuts".into(), panel(Page::Launch, &asking, &clock, f32::MAX)));
            asking.sessions.approvals = serde_json::from_str(include_str!("../../examples/requests.json")).unwrap();
            scenes.push(("Approvals".into(), panel(Page::Work, &asking, &clock, f32::MAX)));
            let question = |question: &str, options: [(&str, &str); 3], several| ebbisle::approvals::Question {
                question: question.into(),
                options: options.map(|(label, about)| ebbisle::approvals::Answer { label: label.into(), about: about.into() }).into(),
                several,
            };
            let mut picking = asking.clone();
            picking.sessions.approvals.requests.remove("r2");
            let one = picking.sessions.approvals.requests.get_mut("r1").unwrap();
            (one.what, one.text, one.always) = ("你選擇".into(), String::new(), None);
            one.questions = vec![
                question("登入要用哪一種方式？", [("Session cookie", "伺服器記住登入狀態"), ("JWT", "不必存在伺服器"), ("OAuth", "交給第三方")], false),
                question("還要一起做哪些？", [("測試", "補上登入的測試"), ("文件", "更新 README"), ("範例", "加一個範例專案")], true),
            ];
            picking.touch.picks.insert("r1".into(), vec![vec![1], vec![0, 2]]);
            scenes.push(("Questions".into(), panel(Page::Work, &picking, &clock, f32::MAX)));
            for (n, alert) in asking.sessions.alerts(&data.sessions, Default::default(), clock.now).iter().enumerate() {
                scenes.push((format!("Approval{n}"), toast(alert, &asking, clock.now, f32::MAX)));
            }
            scenes.push(("Waiting".into(), waiting(&asking.sessions, clock.now)));
            asking.touch.answers = [("r1".into(), Stage::Holding(Choice::Always)), ("r2".into(), Stage::Done(Choice::Once))].into();
            asking.touch.block = Some(((1, 9), (4, 17)));
            scenes.push(("Answered".into(), panel(Page::Work, &asking, &clock, f32::MAX)));
            scenes.push(("Block".into(), panel(Page::Activity, &asking, &clock, f32::MAX)));
            for (name, scene) in scenes {
                for item in &scene.items {
                    let Item::Text { at, text, size, bold, .. } = item else { continue };
                    let real = painter.width(text, *size, *bold);
                    assert!(real <= at.w, "{name}：「{text}」實際寬 {real:.1}，只有 {:.1}", at.w);
                }
                let (w, h, drawn) = pixels(&painter, &scene, 1.5);
                let colors: std::collections::HashSet<_> = drawn.chunks(4).collect();
                assert!(colors.len() > 20, "{theme:?} {name} 幾乎是空白的");
                save(&format!("{theme:?}-{name}"), w, h, &drawn);
            }
        }
    }
}
