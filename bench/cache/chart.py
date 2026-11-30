import html

SERIES = ["var(--series-1)", "var(--series-2)", "var(--series-3)", "var(--series-4)"]


def esc(value):
    return html.escape(str(value))


def fmt(value, places=1):
    if value >= 1000:
        return "{:,.0f}".format(value)
    if value >= 100:
        return "{:.0f}".format(value)
    return "{:.{p}f}".format(value, p=places)


def tile(label, value, unit, note=""):
    return f"""<div class="tile">
<div class="tile-label">{esc(label)}</div>
<div class="tile-value">{esc(value)}<span class="tile-unit">{esc(unit)}</span></div>
<div class="tile-note">{esc(note)}</div>
</div>"""


def bar_rows(items, unit, colour=SERIES[0], places=1):
    scale = max([v for _, v, _ in items] or [1]) or 1
    out = []
    for label, value, note in items:
        width = max(0.5, 100.0 * value / scale)
        out.append(
            f'<div class="row"><div class="row-label">{esc(label)}'
            f'<span class="note">{esc(note)}</span></div>'
            f'<div class="track"><div class="fill" style="width:{width:.2f}%;background:{colour}"'
            f' title="{esc(label)}: {fmt(value, places)}{esc(unit)}"></div></div>'
            f'<div class="row-value">{fmt(value, places)}{esc(unit)}</div></div>'
        )
    return "".join(out)


def stacked_rows(items, keys, unit, places=1):
    scale = max([sum(parts.get(k, 0) for k in keys) for _, parts, _ in items] or [1]) or 1
    out = []
    for label, parts, note in items:
        total = sum(parts.get(k, 0) for k in keys)
        width = max(0.5, 100.0 * total / scale)
        segs = []
        for i, k in enumerate(keys):
            v = parts.get(k, 0)
            if v <= 0:
                continue
            segs.append(
                f'<span class="seg" style="flex:{v:.4f};background:{SERIES[i % len(SERIES)]}"'
                f' title="{esc(label)} — {esc(k)}: {fmt(v, 2)}{esc(unit)}"></span>'
            )
        out.append(
            f'<div class="row"><div class="row-label">{esc(label)}'
            f'<span class="note">{esc(note)}</span></div>'
            f'<div class="track" style="width:{width:.2f}%"><div class="stack">{"".join(segs)}</div></div>'
            f'<div class="row-value">{fmt(total, places)}{esc(unit)}</div></div>'
        )
    return "".join(out)


def legend(labels):
    keys = "".join(
        f'<span class="key"><i style="background:{SERIES[i % len(SERIES)]}"></i>{esc(l)}</span>'
        for i, l in enumerate(labels)
    )
    return f'<div class="legend">{keys}</div>'


def grouped_bars(categories, series, unit, width=680, height=240):
    """series: list of (name, [value per category])"""
    scale = max([max(vals) for _, vals in series] or [1]) or 1
    pad_l, pad_b, pad_t = 52, 46, 12
    plot_w = width - pad_l - 12
    plot_h = height - pad_b - pad_t
    slot = plot_w / max(1, len(categories))
    bar_w = max(4.0, (slot - 10) / max(1, len(series)))
    parts = []
    for gi in range(5):
        y = pad_t + plot_h * gi / 4
        parts.append(
            f'<line x1="{pad_l}" y1="{y:.1f}" x2="{pad_l + plot_w}" y2="{y:.1f}" class="grid"/>'
        )
        parts.append(
            f'<text x="{pad_l - 8}" y="{y + 4:.1f}" class="axis" text-anchor="end">'
            f"{fmt(scale * (4 - gi) / 4, 0)}</text>"
        )
    for ci, cat in enumerate(categories):
        for si, (name, vals) in enumerate(series):
            v = vals[ci]
            h = 0 if scale <= 0 else plot_h * v / scale
            x = pad_l + ci * slot + 5 + si * bar_w
            y = pad_t + plot_h - h
            parts.append(
                f'<rect x="{x:.1f}" y="{y:.1f}" width="{bar_w - 2:.1f}" height="{max(0.0, h):.1f}"'
                f' rx="3" fill="{SERIES[si % len(SERIES)]}">'
                f"<title>{esc(cat)} — {esc(name)}: {fmt(v, 2)}{esc(unit)}</title></rect>"
            )
        parts.append(
            f'<text x="{pad_l + ci * slot + slot / 2:.1f}" y="{height - pad_b + 18}"'
            f' class="axis" text-anchor="middle">{esc(cat)}</text>'
        )
    return (
        f'<svg viewBox="0 0 {width} {height}" class="chart" role="img" '
        f'aria-label="grouped bars">{"".join(parts)}</svg>'
    )


def line_chart(x_labels, series, unit, width=680, height=240, log=False):
    import math

    flat = [v for _, vals in series for v in vals if v > 0]
    top = max(flat or [1])
    bottom = min(flat or [1])

    def pos(v):
        if log:
            lo, hi = math.log10(max(bottom, 1e-3)), math.log10(max(top, 1e-2))
            if hi <= lo:
                return 0.5
            return (math.log10(max(v, 1e-3)) - lo) / (hi - lo)
        return v / top if top else 0

    pad_l, pad_b, pad_t = 56, 44, 12
    plot_w = width - pad_l - 14
    plot_h = height - pad_b - pad_t
    step = plot_w / max(1, len(x_labels) - 1)
    parts = []
    for gi in range(5):
        y = pad_t + plot_h * gi / 4
        share = (4 - gi) / 4
        value = (
            10 ** (math.log10(max(bottom, 1e-3)) + share * (math.log10(max(top, 1e-2)) - math.log10(max(bottom, 1e-3))))
            if log
            else top * share
        )
        parts.append(f'<line x1="{pad_l}" y1="{y:.1f}" x2="{pad_l + plot_w}" y2="{y:.1f}" class="grid"/>')
        parts.append(
            f'<text x="{pad_l - 8}" y="{y + 4:.1f}" class="axis" text-anchor="end">{fmt(value, 1)}</text>'
        )
    for si, (name, vals) in enumerate(series):
        colour = SERIES[si % len(SERIES)]
        points = []
        for i, v in enumerate(vals):
            x = pad_l + i * step
            y = pad_t + plot_h - plot_h * pos(v)
            points.append(f"{x:.1f},{y:.1f}")
        parts.append(
            f'<polyline points="{" ".join(points)}" fill="none" stroke="{colour}" stroke-width="2"/>'
        )
        for i, v in enumerate(vals):
            x = pad_l + i * step
            y = pad_t + plot_h - plot_h * pos(v)
            parts.append(
                f'<circle cx="{x:.1f}" cy="{y:.1f}" r="4.5" fill="{colour}" stroke="var(--surface-1)"'
                f' stroke-width="2"><title>{esc(name)} — run {esc(x_labels[i])}:'
                f" {fmt(v, 2)}{esc(unit)}</title></circle>"
            )
    for i, lab in enumerate(x_labels):
        parts.append(
            f'<text x="{pad_l + i * step:.1f}" y="{height - pad_b + 18}" class="axis"'
            f' text-anchor="middle">{esc(lab)}</text>'
        )
    return (
        f'<svg viewBox="0 0 {width} {height}" class="chart" role="img" '
        f'aria-label="line chart">{"".join(parts)}</svg>'
    )


def table(headers, rows, align=None):
    align = align or []
    head = "".join(f"<th>{esc(h)}</th>" for h in headers)
    body = []
    for r in rows:
        cells = "".join(
            f'<td class="{align[i] if i < len(align) else ""}">{esc(c)}</td>'
            for i, c in enumerate(r)
        )
        body.append(f"<tr>{cells}</tr>")
    return f'<div class="table-wrap"><table><thead><tr>{head}</tr></thead><tbody>{"".join(body)}</tbody></table></div>'


def histogram_bars(labels, series, unit="", width=680, height=220):
    """Grouped/single vertical bars for bucketed distributions. series: [(name, [counts])]"""
    return grouped_bars(labels, series, unit, width=width, height=height)
