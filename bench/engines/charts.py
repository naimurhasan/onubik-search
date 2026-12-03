ROW = 26
GAP = 2
GROUP_GAP = 14
LABEL_W = 108
VALUE_W = 96
PAD = 10
RADIUS = 4


def _scale(value, peak, width):
    if peak <= 0:
        return 0.0
    return max(1.0, value / peak * width)


def _bar(x, y, width, height, colour, title):
    return (
        f'<g><title>{title}</title>'
        f'<rect x="{x}" y="{y:.1f}" width="{width:.1f}" height="{height}" rx="{RADIUS}" '
        f'fill="{colour}"/></g>'
    )


def _text(x, y, content, cls, anchor="start"):
    return f'<text x="{x:.1f}" y="{y:.1f}" class="{cls}" text-anchor="{anchor}">{content}</text>'


def bars(rows, fmt, width=720):
    plot = width - LABEL_W - VALUE_W
    peak = max((value for _, value in rows), default=0)
    height = len(rows) * (ROW + GAP) + PAD * 2
    out = []
    for i, (label, value) in enumerate(rows):
        y = PAD + i * (ROW + GAP)
        length = _scale(value, peak, plot)
        out.append(_text(LABEL_W - 8, y + ROW * 0.68, label, "lbl", "end"))
        out.append(_bar(LABEL_W, y, length, ROW, f"var(--s{i + 1})", f"{label}: {fmt(value)}"))
        out.append(_text(LABEL_W + length + 8, y + ROW * 0.68, fmt(value), "val"))
    return _svg(out, width, height)


def grouped(categories, series, fmt, width=720):
    plot = width - LABEL_W - VALUE_W
    peak = max((v for _, values in series for v in values), default=0)
    bar_h = max(9, (ROW * 2) // len(series) - GAP)
    block = len(series) * (bar_h + GAP)
    height = len(categories) * (block + GROUP_GAP) + PAD * 2
    out = []
    for c, label in enumerate(categories):
        top = PAD + c * (block + GROUP_GAP)
        out.append(_text(LABEL_W - 8, top + block / 2 + 4, label, "lbl", "end"))
        for s, (name, values) in enumerate(series):
            y = top + s * (bar_h + GAP)
            value = values[c]
            length = _scale(value, peak, plot)
            out.append(_bar(LABEL_W, y, length, bar_h, f"var(--s{s + 1})", f"{label} · {name}: {fmt(value)}"))
            out.append(_text(LABEL_W + length + 6, y + bar_h * 0.85, fmt(value), "val sm"))
    return _svg(out, width, height)


def legend(series):
    items = "".join(
        f'<span class="key"><i style="background:var(--s{i + 1})"></i>{name}</span>'
        for i, (name, *_) in enumerate(series)
    )
    return f'<div class="legend">{items}</div>'


def _svg(parts, width, height):
    return (
        f'<svg viewBox="0 0 {width} {height}" width="100%" height="{height}" '
        f'role="img" preserveAspectRatio="xMinYMin meet">{"".join(parts)}</svg>'
    )
