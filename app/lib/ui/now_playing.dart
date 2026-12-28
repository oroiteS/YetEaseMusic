import 'dart:io';
import 'dart:math' as math;
import 'dart:ui';

import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';

import '../src/rust/api/library.dart' as lib;
import '../src/rust/api/playback.dart' as pb;
import '../src/rust/api/types.dart';
import '../state.dart';
import '../theme.dart';
import 'pages/album_page.dart';
import 'player_bar.dart';
import 'rust_image.dart';
import 'shell.dart';
import 'song_actions.dart';
import 'song_list.dart';
import 'widgets.dart';

/// 全屏播放页：封面取色的深色渐变背景 + 黑胶唱片 + 滚动歌词
class NowPlaying extends StatelessWidget {
  const NowPlaying({super.key, required this.onQueue});

  final VoidCallback onQueue;

  @override
  Widget build(BuildContext context) {
    final app = AppState.I;
    return ValueListenableBuilder(
      valueListenable: app.current,
      builder: (context, song, _) => _Backdrop(
        url: song?.coverUrl,
        // 背景铺满全屏，内容避开状态栏和手势条
        child: SafeArea(
          child: LayoutBuilder(
            builder: (context, c) {
              final mobile = c.maxWidth < 760;
              if (mobile) {
                return _MobileNowPlaying(song: song, onQueue: onQueue);
              }
              return Column(
                children: [
                  WindowDragArea(
                    child: SizedBox(
                      height: 72,
                      child: Row(
                        children: [
                          // macOS 全屏播放页左上角让开原生红黄绿三键
                          SizedBox(width: Platform.isMacOS ? 84 : 24),
                          IconBtn(
                            Icons.keyboard_arrow_down_rounded,
                            size: 30,
                            color: Colors.white70,
                            tooltip: '收起',
                            onTap: () => app.nowPlayingOpen.value = false,
                          ),
                          const Spacer(),
                          if (isDesktop && !Platform.isMacOS) const WindowButtons(color: Colors.white70),
                          const SizedBox(width: 16),
                        ],
                      ),
                    ),
                  ),
                  Expanded(
                    child: song == null
                        ? const Center(
                            child: Text('没有正在播放的歌曲', style: TextStyle(color: Colors.white54, fontSize: 16)),
                          )
                        : LayoutBuilder(
                            builder: (context, bc) {
                              final disc = math
                                  .min(bc.maxHeight * 0.78, bc.maxWidth * 0.36)
                                  .clamp(200.0, 560.0);
                              return Row(
                                children: [
                                  Expanded(
                                    flex: 5,
                                    child: Center(
                                      child: Vinyl(song: song, size: disc),
                                    ),
                                  ),
                                  Expanded(
                                    flex: 5,
                                    child: Padding(
                                      padding: const EdgeInsets.only(right: 72, top: 24),
                                      child: Column(
                                        crossAxisAlignment: CrossAxisAlignment.start,
                                        children: [
                                          _SongInfo(song: song),
                                          const SizedBox(height: 28),
                                          Expanded(child: _LyricsOrSimilar(song: song)),
                                        ],
                                      ),
                                    ),
                                  ),
                                ],
                              );
                            },
                          ),
                  ),
                  PlayerBar(dark: true, onQueue: onQueue),
                ],
              );
            },
          ),
        ),
      ),
    );
  }
}

/// 移动端 / 窄屏全屏播放页：现代封面视图、独立歌词/相似页切换、高灵敏进度滑块与完整播控
class _MobileNowPlaying extends StatefulWidget {
  const _MobileNowPlaying({required this.song, required this.onQueue});

  final SongItem? song;
  final VoidCallback onQueue;

  @override
  State<_MobileNowPlaying> createState() => _MobileNowPlayingState();
}

class _MobileNowPlayingState extends State<_MobileNowPlaying> {
  int _tab = 0; // 0: 封面, 1: 歌词, 2: 相似

  @override
  void didUpdateWidget(covariant _MobileNowPlaying old) {
    super.didUpdateWidget(old);
    if (widget.song?.local == true && _tab == 2) _tab = 0;
  }

  @override
  Widget build(BuildContext context) {
    final app = AppState.I;
    final song = widget.song;
    final tabs = song != null && song.local ? const ['歌曲', '歌词'] : const ['歌曲', '歌词', '相似'];
    final activeTab = _tab.clamp(0, tabs.length - 1);

    return Column(
      children: [
        WindowDragArea(
          child: SizedBox(
            height: 56,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 14),
              child: Row(
                children: [
                  if (Platform.isMacOS) const SizedBox(width: 68),
                  IconBtn(
                    Icons.keyboard_arrow_down_rounded,
                    size: 30,
                    box: 40,
                    color: Colors.white.withValues(alpha: 0.85),
                    tooltip: '收起',
                    onTap: () => app.nowPlayingOpen.value = false,
                  ),
                  Expanded(
                    child: Center(
                      child: song == null
                          ? const SizedBox.shrink()
                          : Container(
                              padding: const EdgeInsets.all(3),
                              decoration: BoxDecoration(
                                color: Colors.white.withValues(alpha: 0.10),
                                borderRadius: BorderRadius.circular(20),
                              ),
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  for (final (i, label) in tabs.indexed)
                                    GestureDetector(
                                      behavior: HitTestBehavior.opaque,
                                      onTap: () => setState(() => _tab = i),
                                      child: AnimatedContainer(
                                        duration: const Duration(milliseconds: 160),
                                        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 5),
                                        decoration: BoxDecoration(
                                          color: activeTab == i
                                              ? Colors.white.withValues(alpha: 0.22)
                                              : Colors.transparent,
                                          borderRadius: BorderRadius.circular(17),
                                        ),
                                        child: Text(
                                          label,
                                          style: TextStyle(
                                            color: activeTab == i ? Colors.white : Colors.white60,
                                            fontSize: 13,
                                            fontWeight: activeTab == i ? FontWeight.w600 : FontWeight.w400,
                                          ),
                                        ),
                                      ),
                                    ),
                                ],
                              ),
                            ),
                    ),
                  ),
                  if (song != null)
                    Builder(
                      builder: (ctx) => IconBtn(
                        Icons.more_horiz_rounded,
                        size: 24,
                        box: 40,
                        color: Colors.white.withValues(alpha: 0.85),
                        tooltip: '更多',
                        onTap: () {
                          final box = ctx.findRenderObject() as RenderBox;
                          final pos = box.localToGlobal(Offset(0, box.size.height));
                          showSongMenu(ctx, pos, [song], 0);
                        },
                      ),
                    )
                  else
                    const SizedBox(width: 40),
                ],
              ),
            ),
          ),
        ),
        Expanded(
          child: song == null
              ? const Center(
                  child: Text('没有正在播放的歌曲', style: TextStyle(color: Colors.white54, fontSize: 16)),
                )
              : switch (activeTab) {
                  0 => _MobileCoverStage(song: song, onOpenLyrics: () => setState(() => _tab = 1)),
                  1 => Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 20),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          const SizedBox(height: 6),
                          Text(
                            song.name,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(color: Colors.white, fontSize: 18, fontWeight: FontWeight.w700),
                          ),
                          const SizedBox(height: 2),
                          ArtistLinks(artists: song.artists, style: const TextStyle(color: Colors.white60, fontSize: 13)),
                          const SizedBox(height: 10),
                          Expanded(child: LyricsView(songId: song.id)),
                        ],
                      ),
                    ),
                  _ => Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 16),
                      child: _SimilarList(songId: song.id),
                    ),
                },
        ),
        _MobilePlayerControls(song: song, onQueue: widget.onQueue),
      ],
    );
  }
}

/// 移动端默认主视图：大尺寸圆角封面 + 歌曲信息 + 红心 / 评论
class _MobileCoverStage extends StatelessWidget {
  const _MobileCoverStage({required this.song, required this.onOpenLyrics});

  final SongItem song;
  final VoidCallback onOpenLyrics;

  @override
  Widget build(BuildContext context) {
    final app = AppState.I;
    return LayoutBuilder(
      builder: (context, c) {
        final coverSize = math.min(c.maxWidth - 56, c.maxHeight * 0.64).clamp(180.0, 320.0);
        return Padding(
          padding: const EdgeInsets.symmetric(horizontal: 28),
          child: Column(
            children: [
              Expanded(
                child: Center(
                  child: GestureDetector(
                    onTap: onOpenLyrics,
                    child: ValueListenableBuilder(
                      valueListenable: app.playerState,
                      builder: (context, st, child) => AnimatedScale(
                        scale: st == PlayerState.playing ? 1.0 : 0.92,
                        duration: const Duration(milliseconds: 350),
                        curve: Curves.easeOutCubic,
                        child: child,
                      ),
                      child: Container(
                        width: coverSize,
                        height: coverSize,
                        decoration: BoxDecoration(
                          borderRadius: BorderRadius.circular(20),
                          boxShadow: [
                            BoxShadow(
                              color: Colors.black.withValues(alpha: 0.42),
                              blurRadius: 36,
                              offset: const Offset(0, 18),
                            ),
                          ],
                          border: Border.all(color: Colors.white.withValues(alpha: 0.12), width: 1),
                        ),
                        child: ClipRRect(
                          borderRadius: BorderRadius.circular(19),
                          child: Cover(url: song.coverUrl, size: coverSize, radius: 0),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
              const SizedBox(height: 16),
              Row(
                crossAxisAlignment: CrossAxisAlignment.center,
                children: [
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          song.name,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(
                            color: Colors.white,
                            fontSize: 22,
                            fontWeight: FontWeight.w700,
                            height: 1.25,
                          ),
                        ),
                        const SizedBox(height: 5),
                        ArtistLinks(
                          artists: song.artists,
                          style: const TextStyle(color: Colors.white70, fontSize: 14),
                        ),
                      ],
                    ),
                  ),
                  if (!song.local) ...[
                    const SizedBox(width: 8),
                    LikeButton(song: song, size: 24, color: Colors.white70),
                    const SizedBox(width: 4),
                    IconBtn(
                      Icons.chat_bubble_outline_rounded,
                      size: 22,
                      box: 40,
                      color: Colors.white70,
                      tooltip: '评论',
                      onTap: () => openComments(song),
                    ),
                  ],
                ],
              ),
              const SizedBox(height: 12),
            ],
          ),
        );
      },
    );
  }
}

/// 移动端底部播控区：高灵敏可拖动滑块 + 实时时间戳 + 模式 / 上一首 / 播放 / 下一首 / 队列
class _MobilePlayerControls extends StatelessWidget {
  const _MobilePlayerControls({required this.song, required this.onQueue});

  final SongItem? song;
  final VoidCallback onQueue;

  @override
  Widget build(BuildContext context) {
    final app = AppState.I;
    return Padding(
      padding: const EdgeInsets.fromLTRB(24, 4, 24, 20),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          const _NowPlayingSeekBar(),
          const SizedBox(height: 14),
          Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: [
              ValueListenableBuilder(
                valueListenable: app.mode,
                builder: (context, m, _) => IconBtn(
                  playModeIcon(m),
                  size: 24,
                  box: 44,
                  color: Colors.white70,
                  tooltip: playModeLabel(m),
                  onTap: app.cycleMode,
                ),
              ),
              IconBtn(
                Icons.skip_previous_rounded,
                size: 36,
                box: 48,
                color: Colors.white,
                tooltip: '上一首',
                onTap: pb.previous,
              ),
              ValueListenableBuilder(
                valueListenable: app.playerState,
                builder: (context, st, _) => GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onTap: pb.toggle,
                  child: Container(
                    width: 64,
                    height: 64,
                    decoration: BoxDecoration(
                      color: Colors.white,
                      shape: BoxShape.circle,
                      boxShadow: [
                        BoxShadow(
                          color: Colors.black.withValues(alpha: 0.28),
                          blurRadius: 18,
                          offset: const Offset(0, 6),
                        ),
                      ],
                    ),
                    child: st == PlayerState.loading
                        ? const Padding(
                            padding: EdgeInsets.all(20),
                            child: CircularProgressIndicator(strokeWidth: 2.5, color: Color(0xFF1C1D22)),
                          )
                        : Icon(
                            st == PlayerState.playing ? Icons.pause_rounded : Icons.play_arrow_rounded,
                            color: const Color(0xFF1C1D22),
                            size: 36,
                          ),
                  ),
                ),
              ),
              IconBtn(
                Icons.skip_next_rounded,
                size: 36,
                box: 48,
                color: Colors.white,
                tooltip: '下一首',
                onTap: pb.next,
              ),
              IconBtn(
                Icons.queue_music_rounded,
                size: 24,
                box: 44,
                color: Colors.white70,
                tooltip: '播放列表',
                onTap: onQueue,
              ),
            ],
          ),
        ],
      ),
    );
  }
}

/// 移动端专用进度滑块：36px 触控热区、跟手圆点与实时时间戳
class _NowPlayingSeekBar extends StatefulWidget {
  const _NowPlayingSeekBar();

  @override
  State<_NowPlayingSeekBar> createState() => _NowPlayingSeekBarState();
}

class _NowPlayingSeekBarState extends State<_NowPlayingSeekBar> {
  double? _drag;

  void _seekTo(double frac) {
    final d = AppState.I.duration.value;
    if (d > 0) pb.seek(positionMs: (frac.clamp(0.0, 1.0) * d).round());
  }

  @override
  Widget build(BuildContext context) {
    final app = AppState.I;
    return ListenableBuilder(
      listenable: Listenable.merge([app.position, app.duration, app.buffered]),
      builder: (context, _) {
        final dur = app.duration.value;
        final pos = _drag != null ? (_drag! * dur).round() : app.position.value;
        final played = _drag ?? (dur == 0 ? 0.0 : (app.position.value / dur).clamp(0.0, 1.0));
        final buf = app.buffered.value.clamp(0.0, 1.0);
        final dragging = _drag != null;
        return Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            LayoutBuilder(
              builder: (context, c) {
                final w = c.maxWidth.clamp(1.0, double.infinity).toDouble();
                double frac(Offset local) => (local.dx / w).clamp(0.0, 1.0).toDouble();
                final thumbSize = dragging ? 16.0 : 12.0;
                final trackH = dragging ? 5.0 : 3.5;
                final thumbLeft = (played * w - thumbSize / 2).clamp(0.0, math.max(0.0, w - thumbSize)).toDouble();
                return GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onTapDown: (d) => setState(() => _drag = frac(d.localPosition)),
                  onTapUp: (d) {
                    _seekTo(frac(d.localPosition));
                    setState(() => _drag = null);
                  },
                  onTapCancel: () => setState(() => _drag = null),
                  onHorizontalDragStart: (d) => setState(() => _drag = frac(d.localPosition)),
                  onHorizontalDragUpdate: (d) => setState(() => _drag = frac(d.localPosition)),
                  onHorizontalDragEnd: (_) {
                    if (_drag != null) _seekTo(_drag!);
                    setState(() => _drag = null);
                  },
                  onHorizontalDragCancel: () => setState(() => _drag = null),
                  child: SizedBox(
                    height: 36,
                    child: Stack(
                      alignment: Alignment.centerLeft,
                      children: [
                        Container(
                          height: trackH,
                          decoration: BoxDecoration(
                            color: Colors.white.withValues(alpha: 0.16),
                            borderRadius: BorderRadius.circular(trackH / 2),
                          ),
                        ),
                        FractionallySizedBox(
                          widthFactor: buf,
                          child: Container(
                            height: trackH,
                            decoration: BoxDecoration(
                              color: Colors.white.withValues(alpha: 0.30),
                              borderRadius: BorderRadius.circular(trackH / 2),
                            ),
                          ),
                        ),
                        FractionallySizedBox(
                          widthFactor: played,
                          child: Container(
                            height: trackH,
                            decoration: BoxDecoration(
                              color: Colors.white,
                              borderRadius: BorderRadius.circular(trackH / 2),
                            ),
                          ),
                        ),
                        Positioned(
                          left: thumbLeft,
                          child: AnimatedContainer(
                            duration: const Duration(milliseconds: 100),
                            width: thumbSize,
                            height: thumbSize,
                            decoration: BoxDecoration(
                              color: Colors.white,
                              shape: BoxShape.circle,
                              boxShadow: [
                                BoxShadow(
                                  color: Colors.black.withValues(alpha: 0.35),
                                  blurRadius: 6,
                                ),
                              ],
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                );
              },
            ),
            Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: [
                Text(
                  formatMs(pos),
                  style: const TextStyle(
                    color: Colors.white60,
                    fontSize: 11.5,
                    fontFeatures: [FontFeature.tabularFigures()],
                  ),
                ),
                Text(
                  formatMs(dur),
                  style: const TextStyle(
                    color: Colors.white60,
                    fontSize: 11.5,
                    fontFeatures: [FontFeature.tabularFigures()],
                  ),
                ),
              ],
            ),
          ],
        );
      },
    );
  }
}

class _SongInfo extends StatelessWidget {
  const _SongInfo({required this.song});

  final SongItem song;

  @override
  Widget build(BuildContext context) {
    const meta = TextStyle(color: Colors.white60, fontSize: 14);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          song.name,
          maxLines: 2,
          overflow: TextOverflow.ellipsis,
          style: const TextStyle(color: Colors.white, fontSize: 26, fontWeight: FontWeight.w700, height: 1.25),
        ),
        if (song.subtitle != null) ...[
          const SizedBox(height: 4),
          Text(
            song.subtitle!,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(color: Colors.white54, fontSize: 15),
          ),
        ],
        const SizedBox(height: 10),
        Wrap(
          spacing: 24,
          runSpacing: 4,
          children: [
            Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                const Text('专辑：', style: meta),
                Flexible(
                  child: LinkText(
                    song.albumName,
                    style: meta,
                    onTap: song.local || song.albumId <= 0 ? null : () => openAlbum(song.albumId),
                  ),
                ),
              ],
            ),
            Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                const Text('歌手：', style: meta),
                Flexible(
                  child: ArtistLinks(artists: song.artists, style: meta),
                ),
              ],
            ),
          ],
        ),
      ],
    );
  }
}

/// 背景：从封面取主色压暗做渐变，叠一层大半径模糊的封面
class _Backdrop extends StatefulWidget {
  const _Backdrop({required this.url, required this.child});

  final String? url;
  final Widget child;

  @override
  State<_Backdrop> createState() => _BackdropState();
}

class _BackdropState extends State<_Backdrop> {
  Color _base = const Color(0xFF26323A);

  @override
  void initState() {
    super.initState();
    _extract();
  }

  @override
  void didUpdateWidget(covariant _Backdrop old) {
    super.didUpdateWidget(old);
    if (old.url != widget.url) _extract();
  }

  Future<void> _extract() async {
    final src = sizedImage(widget.url, 64);
    if (src == null) return;
    try {
      final scheme = await ColorScheme.fromImageProvider(provider: cachedImage(src), brightness: Brightness.dark);
      final hsl = HSLColor.fromColor(scheme.primaryContainer);
      final c = hsl
          .withLightness(hsl.lightness.clamp(0.16, 0.24))
          .withSaturation(hsl.saturation.clamp(0.0, 0.45))
          .toColor();
      if (mounted) setState(() => _base = c);
    } catch (_) {}
  }

  @override
  Widget build(BuildContext context) {
    final cover = sizedImage(widget.url, 128);
    return TweenAnimationBuilder<Color?>(
      tween: ColorTween(end: _base),
      duration: const Duration(milliseconds: 800),
      builder: (context, c, child) => DecoratedBox(
        decoration: BoxDecoration(
          gradient: LinearGradient(
            begin: Alignment.topCenter,
            end: Alignment.bottomCenter,
            colors: [c!, Color.lerp(c, Colors.black, 0.55)!],
          ),
        ),
        child: child,
      ),
      child: Stack(
        fit: StackFit.expand,
        children: [
          if (cover != null)
            Opacity(
              opacity: 0.28,
              child: ImageFiltered(
                imageFilter: ImageFilter.blur(sigmaX: 90, sigmaY: 90, tileMode: TileMode.decal),
                child: Image(
                  image: cachedImage(cover),
                  fit: BoxFit.cover,
                  gaplessPlayback: true,
                  errorBuilder: (_, _, _) => const SizedBox.shrink(),
                ),
              ),
            ),
          widget.child,
        ],
      ),
    );
  }
}

/// 黑胶唱片 + 唱臂。播放时唱片旋转、唱臂落下
class Vinyl extends StatefulWidget {
  const Vinyl({super.key, required this.song, required this.size});

  final SongItem song;
  final double size;

  @override
  State<Vinyl> createState() => _VinylState();
}

class _VinylState extends State<Vinyl> with SingleTickerProviderStateMixin {
  late final _spin = AnimationController(vsync: this, duration: const Duration(seconds: 24));

  @override
  void initState() {
    super.initState();
    AppState.I.playerState.addListener(_sync);
    AppState.I.nowPlayingOpen.addListener(_sync);
    _sync();
  }

  // 播放页收起时停掉动画，不白耗 GPU
  void _sync() => AppState.I.isPlaying && AppState.I.nowPlayingOpen.value ? _spin.repeat() : _spin.stop();

  @override
  void dispose() {
    AppState.I.playerState.removeListener(_sync);
    AppState.I.nowPlayingOpen.removeListener(_sync);
    _spin.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final s = widget.size;
    return SizedBox(
      width: s * 1.1,
      height: s * 1.25,
      child: Stack(
        clipBehavior: Clip.none,
        children: [
          Positioned(
            left: s * 0.05,
            top: s * 0.25,
            // Impeller 的 GLES 后端画"圆形 + 渐变/阴影"装饰时会退化成方块，所以一律用 ClipOval 裁剪
            child: ClipOval(
              child: Container(
                width: s,
                height: s,
                color: Colors.white.withValues(alpha: 0.08),
                padding: EdgeInsets.all(s * 0.035),
                child: ClipOval(
                  child: RotationTransition(
                    turns: _spin,
                    child: CustomPaint(
                      painter: _GroovePainter(),
                      child: Center(
                        child: ClipOval(
                          child: Cover(url: widget.song.coverUrl, size: s * 0.62, radius: 0),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
          // 唱臂支点在唱片左上方
          Positioned(
            left: s * 0.05 + s * 0.5 - s * 0.03,
            top: 0,
            child: ValueListenableBuilder(
              valueListenable: AppState.I.playerState,
              builder: (context, st, _) => AnimatedRotation(
                turns: st == PlayerState.playing ? 0 : -0.07,
                duration: const Duration(milliseconds: 450),
                curve: Curves.easeInOutCubic,
                alignment: Alignment.topLeft,
                child: CustomPaint(size: Size(s * 0.35, s * 0.55), painter: _ArmPainter()),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _GroovePainter extends CustomPainter {
  @override
  void paint(Canvas canvas, Size size) {
    final c = size.center(Offset.zero);
    final r = size.width / 2;
    canvas.drawCircle(
      c,
      r,
      Paint()
        ..shader = const RadialGradient(
          colors: [Color(0xFF1A1A1A), Color(0xFF0D0D0D), Color(0xFF222222)],
          stops: [0.0, 0.85, 1.0],
        ).createShader(Rect.fromCircle(center: c, radius: r)),
    );
    final groove = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 0.6
      ..color = Colors.white.withValues(alpha: 0.05);
    for (var rr = r * 0.66; rr < r * 0.97; rr += r * 0.022) {
      canvas.drawCircle(c, rr, groove);
    }
    // 反光
    canvas.drawCircle(
      c,
      r,
      Paint()
        ..shader = SweepGradient(
          colors: [
            Colors.transparent,
            Colors.white.withValues(alpha: 0.07),
            Colors.transparent,
            Colors.white.withValues(alpha: 0.05),
            Colors.transparent,
          ],
        ).createShader(Rect.fromCircle(center: c, radius: r)),
    );
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => false;
}

class _ArmPainter extends CustomPainter {
  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width, h = size.height;
    final pivot = Offset(w * 0.09, w * 0.09);
    final arm = Paint()
      ..color = const Color(0xFFE8E8E8)
      ..strokeWidth = w * 0.045
      ..strokeCap = StrokeCap.round
      ..style = PaintingStyle.stroke;
    final path = Path()
      ..moveTo(pivot.dx, pivot.dy)
      ..lineTo(pivot.dx + w * 0.02, h * 0.5)
      ..quadraticBezierTo(pivot.dx + w * 0.05, h * 0.68, w * 0.62, h * 0.86);
    canvas.drawPath(path, arm);
    // 唱头
    canvas.save();
    canvas.translate(w * 0.66, h * 0.88);
    canvas.rotate(-0.6);
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromCenter(center: Offset.zero, width: w * 0.2, height: w * 0.13),
        Radius.circular(w * 0.03),
      ),
      Paint()..color = const Color(0xFFF5F5F5),
    );
    canvas.restore();
    // 支点
    canvas.drawCircle(pivot, w * 0.09, Paint()..color = const Color(0xFFDDDDDD));
    canvas.drawCircle(pivot, w * 0.04, Paint()..color = const Color(0xFFAAAAAA));
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => false;
}

/// 逐行滚动歌词，点击某行跳转
class LyricsView extends StatefulWidget {
  const LyricsView({super.key, required this.songId});

  final int songId;

  @override
  State<LyricsView> createState() => _LyricsViewState();
}

class _LyricsViewState extends State<LyricsView> {
  List<LyricItem>? _lines;
  Object? _error;
  int _current = -1;
  List<GlobalKey> _keys = const [];
  final _scroll = ScrollController();
  DateTime _userScrolledAt = DateTime(0);

  @override
  void initState() {
    super.initState();
    _load();
    AppState.I.position.addListener(_onPosition);
  }

  @override
  void didUpdateWidget(covariant LyricsView old) {
    super.didUpdateWidget(old);
    if (old.songId != widget.songId) _load();
  }

  @override
  void dispose() {
    AppState.I.position.removeListener(_onPosition);
    _scroll.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    setState(() {
      _lines = null;
      _error = null;
      _current = -1;
    });
    final id = widget.songId;
    try {
      final l = (await pb.lyrics(songId: id)).where((x) => x.text.trim().isNotEmpty).toList();
      if (!mounted || id != widget.songId) return;
      setState(() {
        _lines = l;
        _keys = List.generate(l.length, (_) => GlobalKey());
      });
      if (_scroll.hasClients) _scroll.jumpTo(0);
      _onPosition();
    } catch (e) {
      if (mounted) setState(() => _error = e);
    }
  }

  void _onPosition() {
    final l = _lines;
    if (l == null || l.isEmpty) return;
    final pos = AppState.I.position.value + 300; // 略微提前，视觉上更跟手
    var i = l.lastIndexWhere((x) => x.timeMs <= pos);
    if (i == _current) return;
    setState(() => _current = i);
    // 用户刚手动滚过就暂不自动跟随
    if (DateTime.now().difference(_userScrolledAt) < const Duration(seconds: 3)) return;
    if (i < 0) i = 0;
    final ctx = _keys[i].currentContext;
    if (ctx != null && AppState.I.nowPlayingOpen.value) {
      Scrollable.ensureVisible(
        ctx,
        alignment: 0.4,
        duration: const Duration(milliseconds: 500),
        curve: Curves.easeOutCubic,
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    if (_error != null) return const _LyricHint('歌词加载失败');
    final l = _lines;
    if (l == null) return const SizedBox.shrink();
    if (l.isEmpty) return const _LyricHint('纯音乐，请欣赏');
    return ShaderMask(
      shaderCallback: (r) => const LinearGradient(
        begin: Alignment.topCenter,
        end: Alignment.bottomCenter,
        colors: [Colors.transparent, Colors.white, Colors.white, Colors.transparent],
        stops: [0, 0.12, 0.85, 1],
      ).createShader(r),
      blendMode: BlendMode.dstIn,
      child: NotificationListener<UserScrollNotification>(
        onNotification: (_) {
          _userScrolledAt = DateTime.now();
          return false;
        },
        child: SingleChildScrollView(
          controller: _scroll,
          padding: EdgeInsets.symmetric(vertical: MediaQuery.sizeOf(context).height * 0.2),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [for (var i = 0; i < l.length; i++) _line(i, l[i])],
          ),
        ),
      ),
    );
  }

  Widget _line(int i, LyricItem line) {
    final active = i == _current;
    return Hover(
      key: _keys[i],
      onTap: () => pb.seek(positionMs: line.timeMs),
      builder: (_, h) => AnimatedContainer(
        duration: const Duration(milliseconds: 200),
        padding: const EdgeInsets.symmetric(vertical: 10, horizontal: 12),
        decoration: BoxDecoration(
          color: h ? Colors.white.withValues(alpha: 0.06) : Colors.transparent,
          borderRadius: BorderRadius.circular(Tokens.radiusM),
        ),
        child: AnimatedDefaultTextStyle(
          duration: const Duration(milliseconds: 260),
          curve: Curves.easeOut,
          style: TextStyle(
            color: active ? Colors.white : Colors.white.withValues(alpha: 0.38),
            fontSize: active ? 24 : 19,
            fontWeight: active ? FontWeight.w700 : FontWeight.w500,
            height: 1.35,
            fontFamilyFallback: Theme.of(context).textTheme.bodyMedium?.fontFamilyFallback,
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (active && line.words.isNotEmpty) KaraokeLine(words: line.words) else Text(line.text),
              if (line.translation != null)
                Padding(
                  padding: const EdgeInsets.only(top: 4),
                  child: Text(
                    line.translation!,
                    style: TextStyle(fontSize: active ? 17 : 15, fontWeight: FontWeight.w400),
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

/// 播放页右侧：歌词 / 相似推荐
class _LyricsOrSimilar extends StatefulWidget {
  const _LyricsOrSimilar({required this.song});

  final SongItem song;

  @override
  State<_LyricsOrSimilar> createState() => _LyricsOrSimilarState();
}

class _LyricsOrSimilarState extends State<_LyricsOrSimilar> {
  int _tab = 0;

  @override
  Widget build(BuildContext context) {
    final local = widget.song.local;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        if (!local)
          Container(
            padding: const EdgeInsets.all(3),
            decoration: BoxDecoration(
              color: Colors.white.withValues(alpha: 0.08),
              borderRadius: BorderRadius.circular(20),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                for (final (i, label) in const ['歌词', '相似推荐'].indexed)
                  Hover(
                    onTap: () => setState(() => _tab = i),
                    builder: (_, h) => AnimatedContainer(
                      duration: const Duration(milliseconds: 160),
                      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 6),
                      decoration: BoxDecoration(
                        color: _tab == i ? Colors.white.withValues(alpha: 0.16) : Colors.transparent,
                        borderRadius: BorderRadius.circular(17),
                      ),
                      child: Text(
                        label,
                        style: TextStyle(
                          color: _tab == i || h ? Colors.white : Colors.white60,
                          fontSize: 14,
                          fontWeight: _tab == i ? FontWeight.w600 : FontWeight.w400,
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        const SizedBox(height: 8),
        Expanded(
          child: _tab == 0 || local ? LyricsView(songId: widget.song.id) : _SimilarList(songId: widget.song.id),
        ),
      ],
    );
  }
}

class _SimilarList extends StatefulWidget {
  const _SimilarList({required this.songId});

  final int songId;

  @override
  State<_SimilarList> createState() => _SimilarListState();
}

class _SimilarListState extends State<_SimilarList> {
  late Future<List<SongItem>> _future = lib.similarSongs(id: widget.songId);

  @override
  void didUpdateWidget(covariant _SimilarList old) {
    super.didUpdateWidget(old);
    if (old.songId != widget.songId) _future = lib.similarSongs(id: widget.songId);
  }

  @override
  Widget build(BuildContext context) {
    return FutureBuilder<List<SongItem>>(
      future: _future,
      builder: (context, snap) {
        final list = snap.data;
        if (list == null) {
          return snap.hasError ? const _LyricHint('加载失败') : const SizedBox.shrink();
        }
        if (list.isEmpty) return const _LyricHint('暂无相似推荐');
        return ListView.builder(
          padding: const EdgeInsets.only(top: 8, bottom: 24),
          itemCount: list.length,
          itemExtent: 58,
          itemBuilder: (context, i) {
            final s = list[i];
            return Hover(
              onTap: () => AppState.I.playSongs(list, i),
              builder: (_, h) => Container(
                padding: const EdgeInsets.symmetric(horizontal: 10),
                decoration: BoxDecoration(
                  color: h ? Colors.white.withValues(alpha: 0.08) : Colors.transparent,
                  borderRadius: BorderRadius.circular(Tokens.radiusM),
                ),
                child: Row(
                  children: [
                    Cover(url: s.coverUrl, size: 42, radius: Tokens.radiusS),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Column(
                        mainAxisAlignment: MainAxisAlignment.center,
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            s.name,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(color: Colors.white, fontSize: 14),
                          ),
                          Text(
                            s.artists.map((a) => a.name).join(' / '),
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(color: Colors.white54, fontSize: 12),
                          ),
                        ],
                      ),
                    ),
                    Icon(Icons.play_circle_outline_rounded, color: h ? Colors.white : Colors.white38),
                  ],
                ),
              ),
            );
          },
        );
      },
    );
  }
}

/// 逐字高亮：已唱过的字为白色，正在唱的字从左到右渐变填充。
/// 只有当前行才挂 Ticker，播放时用同步 FFI 每帧读取精确播放位置；暂停时停表，不再每帧重画。
class KaraokeLine extends StatefulWidget {
  const KaraokeLine({super.key, required this.words});

  final List<LyricWordItem> words;

  @override
  State<KaraokeLine> createState() => _KaraokeLineState();
}

class _KaraokeLineState extends State<KaraokeLine> with SingleTickerProviderStateMixin {
  late final Ticker _ticker = createTicker((_) => _readPosition());
  int _pos = 0;

  void _readPosition() {
    final p = pb.positionMs();
    if (p != _pos) setState(() => _pos = p);
  }

  @override
  void initState() {
    super.initState();
    _pos = pb.positionMs();
    AppState.I.playerState.addListener(_sync);
    // 暂停时拖动进度条，位置变了也要跟着刷新
    AppState.I.position.addListener(_onPosition);
    _sync();
  }

  void _sync() {
    if (AppState.I.isPlaying) {
      if (!_ticker.isActive) _ticker.start();
    } else {
      _ticker.stop();
      _readPosition();
    }
  }

  void _onPosition() {
    if (!_ticker.isActive) _readPosition();
  }

  @override
  void dispose() {
    AppState.I.playerState.removeListener(_sync);
    AppState.I.position.removeListener(_onPosition);
    _ticker.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final style = DefaultTextStyle.of(context).style;
    final dim = style.copyWith(color: Colors.white.withValues(alpha: 0.45));
    final lit = style.copyWith(color: Colors.white);
    return Wrap(
      children: [
        for (final w in widget.words)
          _word(
            w.text,
            dim,
            lit,
            w.durationMs <= 0 ? (_pos >= w.startMs ? 1.0 : 0.0) : ((_pos - w.startMs) / w.durationMs).clamp(0.0, 1.0),
          ),
      ],
    );
  }

  Widget _word(String text, TextStyle dim, TextStyle lit, double f) {
    if (f <= 0) return Text(text, style: dim);
    if (f >= 1) return Text(text, style: lit);
    return Stack(
      children: [
        Text(text, style: dim),
        ClipRect(
          child: Align(
            alignment: Alignment.centerLeft,
            widthFactor: f,
            child: Text(text, style: lit),
          ),
        ),
      ],
    );
  }
}

class _LyricHint extends StatelessWidget {
  const _LyricHint(this.text);

  final String text;

  @override
  Widget build(BuildContext context) => Center(
    child: Text(text, style: const TextStyle(color: Colors.white54, fontSize: 18)),
  );
}
