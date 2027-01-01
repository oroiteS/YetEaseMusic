import 'package:flutter/material.dart';

import '../../src/rust/api/library.dart' as lib;
import '../../src/rust/api/types.dart';
import '../../state.dart';
import '../../theme.dart';
import '../song_list.dart';
import '../song_actions.dart';
import '../widgets.dart';
import 'album_page.dart';

/// 歌单详情；`daily` 为 true 时展示每日推荐
class PlaylistPage extends StatefulWidget {
  const PlaylistPage({super.key, required this.id}) : daily = false;
  const PlaylistPage.daily({super.key}) : id = 0, daily = true;

  final int id;
  final bool daily;

  @override
  State<PlaylistPage> createState() => _PlaylistPageState();
}

class _PlaylistPageState extends State<PlaylistPage> {
  late Future<PlaylistDetailInfo> _future = _load();
  String _filter = '';

  Future<PlaylistDetailInfo> _load() async {
    if (!widget.daily) return lib.playlistDetail(id: widget.id);
    final songs = await lib.dailySongs();
    final now = DateTime.now();
    return PlaylistDetailInfo(
      summary: PlaylistItem(
        id: 0,
        name: '每日推荐',
        coverUrl: songs.isEmpty ? null : songs.first.coverUrl,
        trackCount: songs.length,
        playCount: 0,
        creatorName: '${now.month}月${now.day}日 · 根据你的口味生成',
        creatorId: 0,
        subscribed: false,
        specialType: 0,
      ),
      tracks: songs,
    );
  }

  @override
  Widget build(BuildContext context) {
    final gutter = MediaQuery.sizeOf(context).width < 600 ? 16.0 : Tokens.pageGutter;
    return AsyncView<PlaylistDetailInfo>(
      future: _future,
      onRetry: () => setState(() => _future = _load()),
      builder: (context, d) {
        final q = _filter.trim().toLowerCase();
        final tracks = q.isEmpty
            ? d.tracks
            : d.tracks
                  .where(
                    (s) =>
                        s.name.toLowerCase().contains(q) ||
                        s.albumName.toLowerCase().contains(q) ||
                        s.artists.any((a) => a.name.toLowerCase().contains(q)),
                  )
                  .toList();
        return CustomScrollView(
          slivers: [
            SliverPadding(
              padding: EdgeInsets.fromLTRB(gutter, 8, gutter, 16),
              sliver: SliverToBoxAdapter(
                child: _Header(d: d, onFilter: (v) => setState(() => _filter = v)),
              ),
            ),
            if (tracks.isEmpty)
              SliverFillRemaining(hasScrollBody: false, child: EmptyState(text: q.isEmpty ? '空空如也' : '没有匹配的歌曲'))
            else ...[
              SliverPadding(
                padding: EdgeInsets.symmetric(horizontal: gutter),
                sliver: const SliverToBoxAdapter(child: SongListHeader()),
              ),
              SliverPadding(
                padding: EdgeInsets.fromLTRB(gutter, 4, gutter, gutter),
                sliver: SliverSongList(songs: tracks),
              ),
            ],
          ],
        );
      },
    );
  }
}

class _Header extends StatelessWidget {
  const _Header({required this.d, required this.onFilter});

  final PlaylistDetailInfo d;
  final ValueChanged<String> onFilter;

  @override
  Widget build(BuildContext context) {
    final p = context.palette;
    final s = d.summary;
    final liked = s.specialType == 5;
    final meta = [
      if (s.creatorName != null) s.creatorName!,
      if (s.trackCount > 0) '${d.tracks.length} 首',
      if (s.playCount > 0) '播放 ${formatCount(s.playCount)}',
    ].join('  ·  ');
    final canSubscribe = s.id > 0 && s.creatorId != AppState.I.account.value?.userId;

    Widget buildCover(double coverSize) => liked
        ? Container(
            width: coverSize,
            height: coverSize,
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(Tokens.radiusL),
              gradient: const LinearGradient(
                colors: [Color(0xFFFF6B7A), Tokens.accent],
                begin: Alignment.topLeft,
                end: Alignment.bottomRight,
              ),
            ),
            child: Icon(Icons.favorite_rounded, color: Colors.white, size: coverSize * 0.42),
          )
        : Cover(url: s.coverUrl, size: coverSize, radius: Tokens.radiusL);

    List<Widget> buildActions() => [
      PillButton(
        label: '播放全部',
        icon: Icons.play_arrow_rounded,
        primary: true,
        onTap: d.tracks.isEmpty ? null : () => AppState.I.playAll(d.tracks),
      ),
      PillButton(
        label: '均衡随机',
        icon: Icons.shuffle_rounded,
        onTap: d.tracks.isEmpty ? null : () => AppState.I.playShuffled(d.tracks),
      ),
      PillButton(
        label: '完全随机',
        icon: Icons.casino_outlined,
        onTap: d.tracks.isEmpty ? null : () => AppState.I.playShuffled(d.tracks, random: true),
      ),
      PillButton(
        label: '下载全部',
        icon: Icons.download_outlined,
        onTap: d.tracks.isEmpty ? null : () => downloadSongs(d.tracks),
      ),
      // 别人的歌单才显示收藏（自己创建的、每日推荐不显示）
      if (canSubscribe)
        SubscribeButton(
          initial: Future.value(s.subscribed),
          onChange: (on) => lib.setPlaylistSubscribed(id: s.id, enable: on),
          confirmOff: '网易云要求人机验证，第三方客户端无法重新收藏歌单。取消后如需恢复，只能在手机 App 中重新收藏。',
        ),
    ];

    return LayoutBuilder(
      builder: (context, c) {
        // 手机/窄屏下按钮与搜索框独立成行并自动换行，避免溢出右侧导致点击失效
        if (c.maxWidth < 580) {
          return Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  buildCover(104),
                  const SizedBox(width: 14),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          s.name,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w600, height: 1.25),
                        ),
                        const SizedBox(height: 6),
                        Text(
                          meta,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(color: p.textSecondary, fontSize: 12.5, height: 1.4),
                        ),
                        if (d.description != null && d.description!.trim().isNotEmpty) ...[
                          const SizedBox(height: 6),
                          Text(
                            d.description!.trim(),
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(color: p.textTertiary, fontSize: 12, height: 1.45),
                          ),
                        ],
                      ],
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 14),
              Wrap(spacing: 10, runSpacing: 10, children: buildActions()),
              const SizedBox(height: 12),
              _FilterField(onChanged: onFilter, expand: true),
            ],
          );
        }

        final coverSize = c.maxWidth > 700 ? 176.0 : 128.0;
        return Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            buildCover(coverSize),
            const SizedBox(width: 28),
            Expanded(
              child: ConstrainedBox(
                constraints: BoxConstraints(minHeight: coverSize),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisAlignment: MainAxisAlignment.spaceBetween,
                  children: [
                    Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        const SizedBox(height: 6),
                        Text(
                          s.name,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(fontSize: 24, fontWeight: FontWeight.w600, height: 1.25),
                        ),
                        const SizedBox(height: 10),
                        Text(meta, style: TextStyle(color: p.textSecondary, fontSize: 13)),
                        if (d.description != null && d.description!.trim().isNotEmpty) ...[
                          const SizedBox(height: 8),
                          Text(
                            d.description!.trim(),
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(color: p.textTertiary, fontSize: 13, height: 1.5),
                          ),
                        ],
                      ],
                    ),
                    const SizedBox(height: 14),
                    Row(
                      children: [
                        Expanded(
                          child: Wrap(spacing: 10, runSpacing: 10, children: buildActions()),
                        ),
                        const SizedBox(width: 12),
                        _FilterField(onChanged: onFilter),
                      ],
                    ),
                  ],
                ),
              ),
            ),
          ],
        );
      },
    );
  }
}

class _FilterField extends StatelessWidget {
  const _FilterField({required this.onChanged, this.expand = false});

  final ValueChanged<String> onChanged;
  final bool expand;

  @override
  Widget build(BuildContext context) {
    final p = context.palette;
    return ConstrainedBox(
      constraints: BoxConstraints(maxWidth: expand ? double.infinity : 180, maxHeight: 36),
      child: TextField(
        onChanged: onChanged,
        textAlignVertical: TextAlignVertical.center,
        style: const TextStyle(fontSize: 13),
        decoration: InputDecoration(
          hintText: '搜索歌单内歌曲',
          hintStyle: TextStyle(color: p.textTertiary, fontSize: 13),
          prefixIcon: Icon(Icons.search_rounded, size: 18, color: p.textTertiary),
          prefixIconConstraints: const BoxConstraints(minWidth: 34, minHeight: 36),
          filled: true,
          fillColor: p.field,
          isDense: true,
          contentPadding: const EdgeInsets.only(right: 12),
          border: OutlineInputBorder(borderRadius: BorderRadius.circular(Tokens.radiusM), borderSide: BorderSide.none),
        ),
      ),
    );
  }
}
