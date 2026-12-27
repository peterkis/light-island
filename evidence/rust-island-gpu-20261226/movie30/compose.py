"""Pair offscreen Chrome and Rust PNGs by ID. FFmpeg only encodes the preview."""
import argparse
import bisect
import hashlib
from io import BytesIO
import json
import os
import subprocess
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFont, ImageOps, ImageStat

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
PARITY = HERE.parent / 'parity'
FRAMES = PARITY / 'temp'
FONTS = Path(os.environ['WINDIR']) / 'Fonts'
W, H, FPS = 1280, 768, 60
VIEW = 614
SCENES = [
    ('activity', '活动通知', '展开、合并与滚动'),
    ('timer', '个人计时', '按压反馈与数字滚动'),
    ('stack', '活动托盘', '层级切换与返回'),
    ('swipe', '横向滑动', '回弹、划走与撤销'),
    ('reverse', '中途反向', '展开动画的打断与恢复'),
    ('dock', '停靠切换', '悬浮、描边与文字缩放'),
    ('lab', '模拟报告', '预览、遮罩与清除'),
    ('reduced', '减少动态效果', '简化过渡与收起'),
]
INK, MUTED, RULE, ACCENT = '#15202E', '#556474', '#CAD4DF', '#0D7483'


def load(path):
    return json.loads(path.read_text(encoding='utf8'))


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify_inputs(meta, run, reference, candidate):
    # Same track fingerprints as scripts/rust-parity/compare.mjs, including
    # every source paint even if neighboring paints share a 60 Hz interval.
    source = FRAMES / meta['name']
    output = FRAMES / run / meta['name']
    ids = [r['id'] for r in load(source / 'browser.json')]
    inputs = {}

    def sequence(folder):
        joined = hashlib.sha256()
        for name in ids:
            path = folder / (name + '.png')
            inputs[path] = path.read_bytes()
            joined.update(hashlib.sha256(inputs[path]).hexdigest().encode('ascii'))
        return joined.hexdigest()

    meta['chromeSha256'] = sequence(source / 'reference')
    meta['rustSha256'] = sequence(output)
    if (meta['chromeSha256'] != reference['reference']
            or meta['rustSha256'] != candidate['sha256']
            or meta['sourceTimelineSha256'] != reference['timeline']):
        raise ValueError(f"Input fingerprint mismatch for {meta['name']}")
    return inputs


def font(size, bold=False, latin=False):
    name = ('seguisb.ttf' if bold else 'segoeui.ttf') if latin else ('msyhbd.ttc' if bold else 'msyh.ttc')
    return ImageFont.truetype(str(FONTS / name), size)


def schedule(run, track, frames):
    src = FRAMES / track
    out = FRAMES / run / track
    timeline = load(src / 'timeline.json')
    assert (timeline['width'], timeline['height'], timeline['scale']) == (768, 900, 1)
    rows = timeline['frames']
    assert len(rows) == frames and rows[0]['now'] == 0
    geometry = load(out / 'geometry.json')
    ids = [r['id'] for r in rows]
    assert ids == [r['id'] for r in geometry] == [r['id'] for r in load(src / 'browser.json')]
    ticks = [r['now'] for r in rows]
    assert ticks == sorted(ticks)
    # Project both inputs onto the same 60 Hz clock. For simultaneous events
    # use the last paint. Retain the first and last states at each hard cut.
    newest = dict(zip(ticks, ids))
    keys = list(newest)
    duration = ticks[-1]
    count = round(duration * FPS / 1000)
    picks = []
    for j in range(count):
        t = j * 1000 / FPS
        i = bisect.bisect_left(keys, t)
        if i and (i == len(keys) or t - keys[i - 1] < keys[i] - t):
            i -= 1
        picks.append(newest[keys[i]])
    picks[0], picks[-1] = ids[0], ids[-1]
    # Keep the crop stationary across the entire chapter, including an
    # overshooting horizontal drag. Every decoded image is checked below.
    left = min(r['origin'][0] for r in geometry) - 14
    right = max(r['origin'][0] + r['width'] for r in geometry) + 14
    x = round(min(left, max(right - VIEW, (768 - VIEW) / 2)))
    height = round(max(r['origin'][1] + r['height'] for r in geometry)) + 6
    top = 114 + (592 - height) * 2 // 5
    assert 0 <= x <= 768 - VIEW and top + height <= 708
    meta = {
        'name': track, 'sourceFrames': frames, 'sourceDurationMs': duration,
        'frames': count, 'cropX': x, 'viewTop': top, 'viewWidth': VIEW,
        'sourceTimelineSha256': digest(src / 'timeline.json'),
        'sourceIdsSha256': hashlib.sha256('\n'.join(picks).encode()).hexdigest(),
        'sampleIds': [picks[0], picks[count // 2], picks[-1]],
    }
    return meta, [(src / 'reference' / (i + '.png'), out / (i + '.png')) for i in picks]


def backdrop():
    ramp = Image.linear_gradient('L').resize((W, H))
    return ImageOps.colorize(ramp, '#F7F9FB', '#E7EFF5')


def chapter(background, index, top):
    board = background.copy()
    draw = ImageDraw.Draw(board)
    title, subtitle = SCENES[index][1:]
    draw.rounded_rectangle((30, 21, 78, 47), 13, fill=INK)
    for j, height in enumerate([6, 12, 18, 10, 4]):
        x = 40 + j * 6
        draw.rounded_rectangle((x, 34 - height // 2, x + 3, 34 + height // 2), 2, fill='#BCF0EB')
    draw.text((91, 33), 'Samewave', font=font(24, True, True), fill=INK, anchor='lm')
    draw.text((215, 33), '灵动岛', font=font(21, True), fill=INK, anchor='lm')
    draw.line((300, 22, 300, 46), fill=RULE, width=2)
    draw.text((323, 33), title, font=font(24, True), fill=INK, anchor='lm')
    subx = 323 + draw.textlength(title, font=font(24, True)) + 17
    draw.text((subx, 34), subtitle, font=font(17), fill=MUTED, anchor='lm')
    if SCENES[index][0] not in ('lab', 'reduced'):
        draw.text((1248, 33), '离屏演示  ·  合成数据', font=font(17), fill=MUTED, anchor='rm')
    draw.line((30, 66, W - 31, 66), fill=RULE)
    for cx, label in [(320, '原版 Chrome'), (960, 'Rust · GPUI  原版圆环')]:
        draw.text((cx, top - 26), label, font=font(20, True), fill=INK, anchor='mm')
        draw.rectangle((cx - VIEW // 2, top - 3, cx + VIEW // 2 - 1, top - 1), fill='#000000')
    draw.line((640, 84, 640, 688), fill=RULE)
    for i, (_, label, _) in enumerate(SCENES):
        x = 32 + 153 * i
        draw.rounded_rectangle((x, 710, x + 144, 713), 2, fill=ACCENT if i < index else RULE)
        draw.text((x + 72, 737), label, font=font(16, i == index),
                  fill=ACCENT if i == index else MUTED, anchor='mm')
    return board


def composite(board, pair, meta, index, j, inputs):
    frame = board.copy()
    x, top = meta['cropX'], meta['viewTop']
    for cx, path in zip((320, 960), pair):
        with Image.open(BytesIO(inputs[path]) if inputs else path) as image:
            assert image.size == (768, 900)
            rgba = image if image.mode == 'RGBA' else image.convert('RGBA')
            box = rgba.getbbox()
            if not box:
                continue
            if box[0] < x or box[2] > x + VIEW or box[3] + top > 706:
                raise ValueError(f'Visible pixels outside viewport: {path}, {box}, x={x}, top={top}')
            tile = rgba.crop(box)
            frame.paste(tile, (cx - VIEW // 2 + box[0] - x, top + box[1]), tile)
    draw = ImageDraw.Draw(frame)
    if pair[0].stem.endswith('-burn') and meta['name'] in ('lab', 'reduced'):
        # The original fixture holds this stage to show its effect. Native
        # release clears immediately and hands off after only 50 ms.
        draw.text((1248, 33), '按原版时长对齐 · Rust 已清除，实机 50 ms 后进入完成动画',
                  font=font(17), fill=ACCENT, anchor='rm')
    x = 32 + 153 * index
    draw.rounded_rectangle((x, 710, x + round(144 * (j + 1) / meta['frames']), 713), 2, fill=ACCENT)
    return frame


def check_preview(video, metadata, tmp):
    # Decode the complete video and pull one frame per scene through the
    # delivery codec. Check alignment against the uncompressed composition.
    tracks = metadata['tracks']
    targets = '+'.join(f"eq(n,{t['checkFrame']})" for t in tracks)
    subprocess.run([
        'ffmpeg', '-v', 'error', '-xerror', '-y', '-filter_threads', '1',
        '-threads', '1', '-i', str(video), '-vf', f"select='{targets}'",
        '-fps_mode', 'passthrough', '-threads', '1',
        str(tmp / 'decoded-%02d.png'),
    ], check=True)
    for i, track in enumerate(tracks, start=1):
        path = tmp / f'decoded-{i:02d}.png'
        expected = Image.open(tmp / (track['name'] + '-layout.png')).convert('RGB')
        decoded = Image.open(path).convert('RGB')
        delta = ImageChops.difference(expected, decoded)
        track['previewMeanRgbError'] = round(sum(ImageStat.Stat(delta).mean) / 3, 4)
        track['decodedPngSha256'] = digest(path)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('run')
    parser.add_argument('--sample', action='store_true', help='Render a short excerpt from each chapter to temp/')
    parser.add_argument('--expected-exe', default='gpui31.exe', help='Expected native QA executable in ../temp/')
    args = parser.parse_args()
    manifest = PARITY / (args.run + '.json')
    report = load(manifest)
    assert args.run == report['run']
    if not args.sample:
        executable = HERE.parent / 'temp' / Path(args.expected_exe).name
        if report['exe'].lower() != executable.name or report['sha256'] != digest(executable):
            raise ValueError('Final export requires the matching QA comparison manifest and executable.')
    if not args.sample:
        for t in report['tracks']:
            assert t['renderer']['engine'] == 'gpui_renderer_d3d11'
            assert t['renderer']['effects'] == 'classic'
    tmp = HERE / 'temp' / Path(args.expected_exe).stem
    tmp.mkdir(parents=True,exist_ok=True)
    folder = tmp if args.sample else ROOT / 'dist'
    folder.mkdir(exist_ok=True)
    version = Path(args.expected_exe).stem
    video = folder / ('short.mp4' if args.sample else f'samewave-island-motion-{version}.mp4')
    meta_file = tmp / 'short.json' if args.sample else HERE / f'movie-{version}.json'
    if not args.sample and (video.exists() or meta_file.exists()):
        raise ValueError('Use a fresh delivery folder.')
    capture = PARITY / 'capture.json'
    refs = {t['name']: t for t in load(capture)['tracks']}
    runs = {t['name']: t for t in report['tracks']}
    assert len(runs) == len(SCENES) and sum(t['frames'] for t in runs.values()) == report['summary']['frames']
    jobs = [schedule(args.run, name, runs[name]['frames']) for name, _, _ in SCENES]
    metadata = {
        'run': args.run, 'exe': report['exe'], 'exeSha256': report['sha256'],
        'comparisonSha256': digest(manifest), 'captureSha256': digest(capture), 'sampleOnly': args.sample,
        'source': 'Synthetic offscreen Chrome and Rust PNG pairs. 1:1 scale. Closest timestamps at 60 Hz, retaining endpoints. H.264 preview only. Both disposal steps retain the original fixture timing. Native clears immediately and confirms after 50 ms.',
        'sourceDurationMs': sum(m['sourceDurationMs'] for m, _ in jobs),
        'tracks': [],
    }
    output = tmp / 'encoding.mp4'
    cmd = [
        'ffmpeg', '-hide_banner', '-loglevel', 'error', '-y', '-filter_threads', '1',
        '-f', 'rawvideo', '-pixel_format', 'rgb24', '-video_size', f'{W}x{H}',
        '-framerate', str(FPS), '-threads', '1', '-i', 'pipe:0', '-an', '-c:v', 'libx264',
        '-threads', '1', '-preset', 'veryfast', '-crf', '14', '-pix_fmt', 'yuv420p',
        '-vf', 'scale=out_color_matrix=bt709', '-colorspace', 'bt709', '-color_primaries', 'bt709',
        '-color_trc', 'bt709', '-movflags', '+faststart', str(output),
    ]
    bg = backdrop()
    total = 0
    with subprocess.Popen(cmd, stdin=subprocess.PIPE) as encoder:
        for i, (meta, pairs) in enumerate(jobs):
            name = meta['name']
            # Encode the exact bytes that passed the hashes, one chapter at a time.
            inputs = None if args.sample else verify_inputs(meta, args.run, refs[name], runs[name])
            board = chapter(bg, i, meta['viewTop'])
            offset = total
            # Select high-motion excerpts for the short layout and codec check.
            start = round([1.50, 1.25, .64, .31, .50, 1.20, 5.75, .99][i] * FPS)
            ids = range(start, min(len(pairs), start + 12)) if args.sample else range(len(pairs))
            for j in ids:
                frame = composite(board, pairs[j], meta, i, j, inputs)
                if j == start:
                    frame.save(tmp / (meta['name'] + '-layout.png'))
                encoder.stdin.write(frame.tobytes())
                total += 1
            del inputs
            metadata['tracks'].append(dict(meta, firstOutputFrame=offset, encodedFrames=total - offset,
                                           checkFrame=offset + (0 if args.sample else start),
                                           checkSourceId=pairs[start][0].stem))
            print(meta['name'], total, flush=True)
        encoder.stdin.close()
        if encoder.wait() != 0:
            raise RuntimeError('ffmpeg failed')
    probe = json.loads(subprocess.check_output([
        'ffprobe', '-v', 'error', '-show_entries',
        'stream=codec_name,width,height,pix_fmt,avg_frame_rate,duration,nb_frames', '-of', 'json', str(output),
    ]))['streams'][0]
    assert probe['avg_frame_rate'] == f'{FPS}/1' and int(probe['nb_frames']) == total
    assert probe['codec_name'] == 'h264' and (probe['width'], probe['height']) == (W, H)
    assert abs(float(probe['duration']) - total / FPS) < .001
    if not args.sample:
        assert abs(float(probe['duration']) * 1000 - metadata['sourceDurationMs']) < 1000 / FPS
    check_preview(output, metadata, tmp)
    output.replace(video)
    metadata.update(video=video.relative_to(ROOT).as_posix(), stream=probe, bytes=video.stat().st_size, sha256=digest(video))
    meta_file.write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + '\n', encoding='utf8')
    print(probe, metadata['sha256'], flush=True)


if __name__ == '__main__':
    main()
