use super::filters::FilterGraph;
use super::plan::{Canvas, ExportPlan};
use super::MediaClip;

/// 画框遮罩：尺寸已知时预渲染单帧循环复用，宽度未知时退化为逐帧 geq。
enum CameraMask {
    None,
    Looped {
        width: i64,
        height: i64,
        radius: i64,
    },
    Inline {
        radius: i64,
    },
}

pub(super) struct CameraPlacement<'a> {
    media: &'a MediaClip,
    canvas: &'a Canvas,
    follow_zoom: bool,
    x: String,
    y: String,
    pub(super) width: Option<i64>,
    pub(super) height: i64,
    pub(super) circle: bool,
    /// 画框圆角像素，柔和模糊据此生成“外圈模糊、中心清晰”的玻璃边框
    pub(super) radius: i64,
    mask: CameraMask,
    pub(super) soft: bool,
    /// 柔和模糊强度 0–1
    pub(super) soft_blur: f64,
    /// 阴影强度 0–1，0 时不生成阴影滤镜
    shadow: f64,
    mirror: bool,
}

impl<'a> CameraPlacement<'a> {
    fn new(media: &'a MediaClip, canvas: &'a Canvas, follow_zoom: bool) -> Self {
        let (width, height) = camera_size(media, canvas);
        let (x, y) = overlay_position(media, canvas, follow_zoom, 0);
        Self {
            media,
            canvas,
            follow_zoom,
            x,
            y,
            width,
            height,
            circle: media.shape == "circle",
            radius: ring_radius(media, width.unwrap_or(height), height),
            mask: camera_mask(media, width, height),
            soft: media.frame_style == "soft",
            soft_blur: media.soft_blur.clamp(0.0, 1.0),
            shadow: media.shadow.clamp(0.0, 1.0),
            mirror: media.mirror,
        }
    }

    pub(super) fn short_side(&self) -> f64 {
        self.width.unwrap_or(self.height).min(self.height).max(16) as f64
    }

    /// 阴影图层比画框多一圈透明补边，位置要按外扩后的尺寸重新计算
    fn shadow_position(&self, pad: i64) -> (String, String) {
        overlay_position(self.media, self.canvas, self.follow_zoom, pad)
    }
}

pub(super) struct CameraSource<'a> {
    pub(super) input: usize,
    pub(super) media: &'a MediaClip,
    pub(super) fps: u32,
}

pub(super) fn append_cameras(graph: &mut FilterGraph, plan: &ExportPlan<'_>, follow_zoom: bool) {
    // 跟随缩放的摄像头必须叠在 zoom 之前，其余摄像头固定在整幅场景之上。
    let cameras = plan.inputs.media.iter().filter(|indexed| {
        indexed.clip.kind == "camera"
            && indexed.clip.follow_zoom == follow_zoom
            && indexed.clip.frame_style != "hidden"
    });
    for indexed in cameras {
        let media = indexed.clip;
        let source = CameraSource {
            input: indexed.input,
            media,
            fps: plan.canvas.fps,
        };
        let placement = CameraPlacement::new(media, &plan.canvas, follow_zoom);
        append_camera(graph, &source, &placement);
    }
}

fn append_camera(
    graph: &mut FilterGraph,
    source: &CameraSource<'_>,
    placement: &CameraPlacement<'_>,
) {
    let camera = append_camera_video(graph, source, placement);
    let window = time_window(source.media);
    // 开了阴影后摄像头主体会先被 split 出来，叠加时要用前景分支而不是原始标签
    let foreground = if placement.shadow > 0.0 {
        append_camera_shadow(graph, source, placement, &camera);
        format!("[camera_fg{}]", source.input)
    } else {
        camera
    };
    let output = format!("[camera_out{}]", source.input);
    // 坐标表达式含逗号（min/max），必须整体加引号，否则会被当成滤镜参数分隔符
    graph.filters.push(format!(
        "{}{foreground}overlay='{}':'{}':eof_action=pass:enable='{window}'{output}",
        graph.composed, placement.x, placement.y
    ));
    graph.composed = output;
    graph.needs_final_format = true;
}

/// 单层阴影的比例，均相对画框短边：向下偏移、模糊半径、不透明度
struct ShadowRatio {
    offset: f64,
    blur: f64,
    alpha: f64,
}

/// 原版是两层阴影叠出来的 macOS 观感：外层远而淡，内层紧贴轮廓定边。
/// 比例按画框短边计算，满强度时比原版更重，滑杆拖动才看得出差别。
const SHADOW_LAYERS: [ShadowRatio; 2] = [
    ShadowRatio {
        offset: 0.09,
        blur: 0.20,
        alpha: 0.50,
    },
    ShadowRatio {
        offset: 0.02,
        blur: 0.04,
        alpha: 0.62,
    },
];

/// 阴影只处理摄像头画框本身：先缩到 1/4，模糊后再放大，开销远小于全画布。
/// 强度 0–1 线性放大偏移、模糊与不透明度，0 时上层已跳过，不会进入这里。
fn append_camera_shadow(
    graph: &mut FilterGraph,
    source: &CameraSource<'_>,
    placement: &CameraPlacement<'_>,
    camera: &str,
) {
    let input = source.input;
    let window = time_window(source.media);
    let short = placement.short_side();
    let strength = placement.shadow;
    let foreground = format!("[camera_fg{input}]");
    let sources = [
        format!("[camera_shadow_ambient{input}]"),
        format!("[camera_shadow_contact{input}]"),
    ];
    graph.filters.push(format!(
        "{camera}split=3{foreground}{}{}",
        sources[0], sources[1]
    ));
    let mut composed = graph.composed.clone();
    for (index, ratio) in SHADOW_LAYERS.iter().enumerate() {
        let shadow = format!("[camera_shadow_layer{input}{index}]");
        let shadowed = format!("[camera_shadow_out{input}{index}]");
        // 在 1/4 画框上模糊，sigma 也按 1/4 换算；CSS 模糊半径约等于 2 倍 sigma
        let sigma = (short * ratio.blur * strength / 8.0).max(0.1);
        // gblur 不向画面外扩散，先补一圈透明边，阴影外侧才有渐隐空间
        let pad = (sigma * 3.0).ceil().max(1.0) as i64;
        let (x, y) = placement.shadow_position(pad * 4);
        graph.filters.push(format!(
            "{src}format=rgba,scale=iw/4:ih/4,pad=iw+{pad2}:ih+{pad2}:{pad}:{pad}:black@0,colorchannelmixer=rr=0:gg=0:bb=0:aa={:.3},gblur=sigma={sigma:.2},scale=iw*4:ih*4{shadow}",
            ratio.alpha * strength,
            src = sources[index],
            pad2 = pad * 2
        ));
        graph.filters.push(format!(
            "{composed}{shadow}overlay='{x}':'({y})+({:.1})':eof_action=pass:enable='{window}'{shadowed}",
            short * ratio.offset * strength
        ));
        composed = shadowed;
    }
    graph.composed = composed;
}

fn append_camera_video(
    graph: &mut FilterGraph,
    source: &CameraSource<'_>,
    placement: &CameraPlacement,
) -> String {
    let input = source.input;
    let label = format!("[camera{input}]");
    let mut chain = camera_chain(placement, source.fps);
    chain.push_str(&format!(
        ",setpts=(PTS-STARTPTS)/{}+{:.6}/TB",
        source.media.speed.clamp(0.1, 16.0),
        source.media.timeline_start.max(0.0)
    ));
    match &placement.mask {
        CameraMask::None | CameraMask::Inline { .. } => {
            graph.filters.push(format!("[{input}:v]{chain}{label}"));
        }
        CameraMask::Looped {
            width,
            height,
            radius,
        } => {
            let raw = format!("[camera_raw{input}]");
            let mask = format!("[camera_mask{input}]");
            graph.filters.push(format!("[{input}:v]{chain}{raw}"));
            graph.filters.push(looped_mask(
                *width,
                *height,
                *radius,
                placement.circle,
                source.fps,
                &mask,
            ));
            graph.filters.push(format!("{raw}{mask}alphamerge{label}"));
        }
    }
    if placement.soft {
        super::camera_soft_blur::append_soft_blur(graph, source, placement, &label)
    } else {
        label
    }
}

fn ring_radius(media: &MediaClip, width: i64, height: i64) -> i64 {
    if media.shape == "circle" {
        return width.min(height).max(2) / 2;
    }
    if media.shape == "rect" {
        return 0;
    }
    (media.corner_radius.clamp(0.0, 0.5) * width.min(height) as f64).round() as i64
}

fn camera_chain(placement: &CameraPlacement, fps: u32) -> String {
    let mut chain = format!("fps={fps},");
    if placement.circle {
        chain.push_str("crop='min(iw,ih)':'min(ih,iw)',");
    }
    match placement.width {
        Some(width) => chain.push_str(&format!(
            "scale={width}:{}:force_original_aspect_ratio=increase,crop={width}:{},",
            placement.height, placement.height
        )),
        None => chain.push_str(&format!("scale=-2:{},", placement.height)),
    }
    chain.push_str("setsar=1,");
    if placement.mirror {
        chain.push_str("hflip,");
    }
    chain.push_str("format=rgba");
    if let CameraMask::Inline { radius } = placement.mask {
        chain.push_str(&format!(
            ",geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='{}'",
            symbolic_rounded_alpha(radius)
        ));
    }
    chain
}

/// 圆角/圆形遮罩与画面内容无关，生成一帧后循环复用，避免逐帧全框 geq。
pub(super) fn looped_mask(
    width: i64,
    height: i64,
    radius: i64,
    circle: bool,
    fps: u32,
    label: &str,
) -> String {
    let alpha = if circle {
        "if(lte((X-W/2)*(X-W/2)+(Y-H/2)*(Y-H/2),(W/2)*(W/2)),255,0)".to_owned()
    } else {
        super::filters::rounded_alpha(width, height, radius)
    };
    format!(
        "color=c=white:s={width}x{height}:r={fps}:d={:.6},format=rgba,geq=r=255:g=255:b=255:a='{alpha}',loop=loop=-1:size=1:start=0,setpts=N/({fps}*TB),format=rgba,alphaextract{label}",
        1.0 / fps as f64
    )
}

fn time_window(media: &MediaClip) -> String {
    let start = media.timeline_start.max(0.0);
    let end = start + media.output_duration();
    format!("between(t\\,{start:.3}\\,{end:.3})")
}

/// 显式宽高按整幅画布比例换算；缺省高度沿用录屏内框的 28% × scale。
fn camera_size(media: &MediaClip, canvas: &Canvas) -> (Option<i64>, i64) {
    let scale = media.scale.clamp(0.2, 3.0);
    let default_height = even((canvas.inner_height as f64 * 0.28 * scale).round() as i64).max(32);
    let width = media
        .box_width
        .map(|value| even((value.clamp(0.05, 0.95) * canvas.width as f64).round() as i64).max(32));
    let height = media
        .box_height
        .map(|value| even((value.clamp(0.05, 0.95) * canvas.height as f64).round() as i64).max(32))
        .unwrap_or(default_height);
    if media.shape == "circle" {
        let side = width.unwrap_or(height).min(height).max(32);
        return (Some(side), side);
    }
    // 柔和模糊需要在已知画框上生成环形遮罩，未指定宽度时按正方形处理
    if media.frame_style == "soft" && width.is_none() {
        return (Some(height), height);
    }
    (width, height)
}

fn camera_mask(media: &MediaClip, width: Option<i64>, height: i64) -> CameraMask {
    if media.shape == "circle" {
        let side = width.unwrap_or(height);
        return CameraMask::Looped {
            width: side,
            height: side,
            radius: 0,
        };
    }
    if media.shape == "rect" {
        return CameraMask::None;
    }
    match width {
        Some(width) => {
            let radius =
                (media.corner_radius.clamp(0.0, 0.5) * width.min(height) as f64).round() as i64;
            if radius <= 0 {
                CameraMask::None
            } else {
                CameraMask::Looped {
                    width,
                    height,
                    radius,
                }
            }
        }
        None => {
            let radius = (media.corner_radius.clamp(0.0, 0.5) * height as f64).round() as i64;
            if radius <= 0 {
                CameraMask::None
            } else {
                CameraMask::Inline { radius }
            }
        }
    }
}

/// 自由坐标按整幅画布解释；九宫格锚点固定在录屏内框，与旧工程保持一致。
/// pad 是图层比画框额外外扩的像素（阴影补边），锚点间距要相应内收，画框才落在原处。
fn overlay_position(
    media: &MediaClip,
    canvas: &Canvas,
    follow_zoom: bool,
    pad: i64,
) -> (String, String) {
    if let (Some(x), Some(y)) = (media.x, media.y) {
        let (offset_x, offset_y, layer_w, layer_h) = if follow_zoom {
            (
                canvas.pad_x as f64,
                canvas.pad_y as f64,
                canvas.inner_width as f64,
                canvas.inner_height as f64,
            )
        } else {
            (0.0, 0.0, canvas.width as f64, canvas.height as f64)
        };
        let cx = (x * canvas.width as f64 - offset_x) / layer_w;
        let cy = (y * canvas.height as f64 - offset_y) / layer_h;
        return (
            format!("max(0,min({cx:.6}*W-w/2,W-w))"),
            format!("max(0,min({cy:.6}*H-h/2,H-h))"),
        );
    }
    let margin_x = (media.margin.clamp(0.0, 0.3) * canvas.inner_width as f64).round() as i64;
    let margin_y = (media.margin.clamp(0.0, 0.3) * canvas.inner_height as f64).round() as i64;
    let (inset_x, inset_y) = if follow_zoom {
        (0, 0)
    } else {
        (canvas.pad_x, canvas.pad_y)
    };
    let x = if media.position.ends_with("Left") {
        (inset_x + margin_x - pad).to_string()
    } else if media.position.ends_with("Right") {
        format!("W-w-{}", inset_x + margin_x - pad)
    } else {
        "(W-w)/2".to_owned()
    };
    let y = if media.position.starts_with("top") {
        (inset_y + margin_y - pad).to_string()
    } else if media.position.starts_with("bottom") {
        format!("H-h-{}", inset_y + margin_y - pad)
    } else {
        "(H-h)/2".to_owned()
    };
    (x, y)
}

/// 宽度未知时无法预渲染遮罩，用 W/H 符号表达式保留圆角形状。
/// 与 rounded_alpha 一样，角落判断必须乘 255 才能得到不透明像素。
fn symbolic_rounded_alpha(radius: i64) -> String {
    let r2 = radius * radius;
    let r = radius;
    format!(
        "if(lt(X,{r})*lt(Y,{r}),255*lte((X-{r})*(X-{r})+(Y-{r})*(Y-{r}),{r2}),\
if(gt(X,W-{r})*lt(Y,{r}),255*lte((X-(W-{r}))*(X-(W-{r}))+(Y-{r})*(Y-{r}),{r2}),\
if(lt(X,{r})*gt(Y,H-{r}),255*lte((X-{r})*(X-{r})+(Y-(H-{r}))*(Y-(H-{r})),{r2}),\
if(gt(X,W-{r})*gt(Y,H-{r}),255*lte((X-(W-{r}))*(X-(W-{r}))+(Y-(H-{r}))*(Y-(H-{r})),{r2}),255))))"
    )
}

fn even(value: i64) -> i64 {
    (value / 2) * 2
}
