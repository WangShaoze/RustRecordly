use super::camera::{looped_mask, CameraPlacement, CameraSource};
use super::filters::FilterGraph;

/// 原版柔和模糊的观感更接近“氛围光带”：整层先均匀虚化，中心再用羽化遮罩压回清晰，
/// 最外圈用更宽的羽化遮罩收边，因此几乎看不到硬边界。
pub(super) fn append_soft_blur(
    graph: &mut FilterGraph,
    source: &CameraSource<'_>,
    placement: &CameraPlacement<'_>,
    camera: &str,
) -> String {
    let input = source.input;
    // 羽化带占短边 6%–16%：强度越大，模糊越重、外缘退得越开
    let inset = placement.short_side() * (0.06 + 0.10 * placement.soft_blur);
    // 原版的模糊半径取羽化带的 3/8，CSS blur() 的参数即高斯 sigma
    let sigma = inset * 0.375;
    let fade = append_shape_mask(
        graph,
        source,
        placement,
        ShapeMask {
            tag: "softfade",
            shrink: inset.round().max(1.0) as i64,
            sigma,
        },
    );
    let core = append_shape_mask(
        graph,
        source,
        placement,
        ShapeMask {
            tag: "softcore",
            shrink: (inset * 2.0).round().max(1.0) as i64,
            sigma,
        },
    );
    let blur_src = format!("[camera_softblur_src{input}]");
    let sharp_src = format!("[camera_softsharp_src{input}]");
    let blurred = format!("[camera_softblur{input}]");
    let sharp = format!("[camera_softsharp{input}]");
    let merged = format!("[camera_softmerged{input}]");
    let soft = format!("[camera_soft{input}]");
    graph
        .filters
        .push(format!("{camera}format=rgba,split=2{blur_src}{sharp_src}"));
    graph
        .filters
        .push(format!("{blur_src}gblur=sigma={sigma:.2}{blurred}"));
    // 中心区域用羽化遮罩单独取清晰画面，再叠回模糊层，形成内清外虚的过渡
    graph
        .filters
        .push(format!("{sharp_src}{core}alphamerge{sharp}"));
    graph
        .filters
        .push(format!("{blurred}{sharp}overlay=0:0:format=auto{merged}"));
    // 最后一层宽羽化替代 alpha，外缘与背景自然衔接
    graph
        .filters
        .push(format!("{merged}{fade}alphamerge{soft}"));
    soft
}

/// 描述一张与画面内容无关的形状遮罩：可内缩、可高斯羽化。
struct ShapeMask {
    tag: &'static str,
    shrink: i64,
    sigma: f64,
}

/// 生成灰度形状遮罩；只与画框尺寸有关，单帧渲染后循环复用，不增加逐帧开销。
fn append_shape_mask(
    graph: &mut FilterGraph,
    source: &CameraSource<'_>,
    placement: &CameraPlacement<'_>,
    spec: ShapeMask,
) -> String {
    let input = source.input;
    let (width, height) = (
        placement.width.unwrap_or(placement.height),
        placement.height,
    );
    let raw = format!("[camera_{}_raw{input}]", spec.tag);
    let output = format!("[camera_{}{input}]", spec.tag);
    graph.filters.push(looped_mask(
        width - spec.shrink * 2,
        height - spec.shrink * 2,
        (placement.radius - spec.shrink).max(0),
        placement.circle,
        source.fps,
        &raw,
    ));
    let mut chain = String::new();
    if spec.shrink > 0 {
        chain.push_str(&format!(
            "pad={width}:{height}:{}:{}:black,",
            spec.shrink, spec.shrink
        ));
    }
    chain.push_str("format=gray");
    if spec.sigma > 0.0 {
        chain.push_str(&format!(",gblur=sigma={:.2}", spec.sigma));
    }
    graph.filters.push(format!("{raw}{chain}{output}"));
    output
}
