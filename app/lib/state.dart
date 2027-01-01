import 'dart:async';
import 'dart:io';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart' show Int64List;

import 'package:flutter/material.dart';

import 'src/rust/api/desktop_lyrics.dart' as dl;
import 'src/rust/api/library.dart' as lib;
import 'src/rust/api/playback.dart' as pb;
import 'src/rust/api/types.dart';

/// 全局界面状态。数据源都在 Rust，这里只是把事件变成可监听的值。
class AppState {
  AppState._();
  static final AppState I = AppState._();

  // 账号
  final account = ValueNotifier<AccountInfo?>(null);
  final myPlaylists = ValueNotifier<List<PlaylistItem>>(const []);
  final likedIds = ValueNotifier<Set<int>>(const {});

  // 播放
  final playerState = ValueNotifier(PlayerState.stopped);
  final position = ValueNotifier(0);
  final duration = ValueNotifier(0);
  final buffered = ValueNotifier(0.0);
  final current = ValueNotifier<SongItem?>(null);
  final queue = ValueNotifier<List<SongItem>>(const []);
  final heartbeat = ValueNotifier(false);
  final startingHeartbeat = ValueNotifier(false);
  int _snapshotVersion = 0;
  final queueIndex = ValueNotifier<int?>(null);
  final mode = ValueNotifier(PlayOrder.sequential);
  final volume = ValueNotifier(0.8);
  final settings = ValueNotifier<AppSettings?>(null);

  /// 当前歌曲的红心数与评论数（官方样式的 "100w+" / "1w+"）
  final likeCountText = ValueNotifier<String?>(null);
  final commentCountText = ValueNotifier<String?>(null);

  /// 桌面歌词窗口是否开着
  final desktopLyrics = ValueNotifier(false);
  Process? _lyricsProc;

  /// 打开 / 关闭桌面歌词（独立进程，通过本机回环端口接收歌词与进度）
  Future<void> toggleDesktopLyrics() async {
    final running = _lyricsProc;
    if (running != null) {
      running.kill();
      _lyricsProc = null;
      desktopLyrics.value = false;
      return;
    }
    try {
      final port = await dl.desktopLyricsServe();
      final p = await Process.start(Platform.resolvedExecutable, ['--desktop-lyrics', '--port=$port']);
      p.stdout.drain<void>();
      p.stderr.drain<void>();
      _lyricsProc = p;
      desktopLyrics.value = true;
      p.exitCode.then((_) {
        if (_lyricsProc == p) {
          _lyricsProc = null;
          desktopLyrics.value = false;
        }
      });
    } catch (e) {
      notify('桌面歌词打开失败：${friendlyError(e)}');
    }
  }

  /// 关闭桌面歌词进程（退出程序前调用）
  void stopDesktopLyrics() {
    _lyricsProc?.kill();
    _lyricsProc = null;
    desktopLyrics.value = false;
  }

  /// 系统媒体控件请求显示窗口时自增
  final raiseRequests = ValueNotifier(0);

  /// 托盘菜单选了「退出」时自增
  final quitRequests = ValueNotifier(0);

  /// 系统托盘是否可用（Linux 桌面没有托盘宿主时为 false）
  final trayAvailable = ValueNotifier(false);

  /// 下载列表或进度变化时自增，下载页据此刷新
  final downloadsTick = ValueNotifier(0);

  // 界面
  final nowPlayingOpen = ValueNotifier(false);
  final themeMode = ValueNotifier(ThemeMode.system);
  final uiScale = ValueNotifier(1.0);
  final _notices = StreamController<String>.broadcast();
  Stream<String> get notices => _notices.stream;

  bool get isPlaying => playerState.value == PlayerState.playing;

  Future<void> start() async {
    pb.events().listen(_onEvent);
    await _syncSnapshot(initial: true);
    _loadCounts(current.value);
    _applySettings(await pb.getSettings());
    await refreshAccount();
  }

  void notify(String msg) => _notices.add(msg);

  void _onEvent(UiEvent e) {
    switch (e) {
      case UiEvent_State(:final field0):
        playerState.value = field0;
      case UiEvent_Position(:final positionMs, :final durationMs, buffered: final b):
        position.value = positionMs;
        if (durationMs > 0) duration.value = durationMs;
        buffered.value = b;
      case UiEvent_TrackChanged(:final field0):
        current.value = field0;
        _loadCounts(field0);
        position.value = 0;
        duration.value = field0?.durationMs ?? 0;
        buffered.value = 0;
        _syncSnapshot();
      case UiEvent_QueueChanged():
        _syncSnapshot();
      case UiEvent_SettingsChanged():
        pb.getSettings().then(_applySettings);
      case UiEvent_DownloadsChanged():
        downloadsTick.value++;
      case UiEvent_Raise():
        raiseRequests.value++;
      case UiEvent_Quit():
        quitRequests.value++;
      case UiEvent_Notice(:final field0):
        notify(field0);
      case UiEvent_Error(:final field0):
        notify('播放出错：${friendlyError(field0)}');
    }
  }

  void _applySettings(AppSettings s) {
    settings.value = s;
    mode.value = s.mode;
    volume.value = s.volume;
    uiScale.value = s.uiScale;
    themeMode.value = switch (s.theme) {
      ThemePref.light => ThemeMode.light,
      ThemePref.dark => ThemeMode.dark,
      ThemePref.system => ThemeMode.system,
    };
  }

  /// 修改外观偏好（立即生效并持久化）
  void setAppearance({double? scale, ThemeMode? theme}) {
    if (scale != null) uiScale.value = scale;
    if (theme != null) themeMode.value = theme;
    pb.setAppearance(
      uiScale: uiScale.value,
      theme: switch (themeMode.value) {
        ThemeMode.light => ThemePref.light,
        ThemeMode.dark => ThemePref.dark,
        ThemeMode.system => ThemePref.system,
      },
    );
  }

  Future<void> _loadCounts(SongItem? s) async {
    likeCountText.value = null;
    commentCountText.value = null;
    if (s == null || s.local) return;
    final id = s.id;
    lib
        .songLikeCount(id: id)
        .then((c) {
          if (current.value?.id == id) likeCountText.value = c.text;
        })
        .catchError((_) {});
    lib
        .songComments(id: id, offset: 0, beforeMs: 0)
        .then((c) {
          if (current.value?.id == id) commentCountText.value = shortCount(c.total);
        })
        .catchError((_) {});
  }

  /// 丢弃过期快照，启动后由实时事件更新播放状态和进度。
  Future<void> _syncSnapshot({bool initial = false}) async {
    final version = ++_snapshotVersion;
    final s = await pb.snapshot();
    if (version != _snapshotVersion) return;
    if (initial) {
      playerState.value = s.state;
      position.value = s.positionMs;
      duration.value = s.durationMs > 0 ? s.durationMs : s.current?.durationMs ?? 0;
    }
    heartbeat.value = s.heartbeat;
    current.value = s.current;
    queue.value = s.queue;
    queueIndex.value = s.queueIndex;
    mode.value = s.mode;
    volume.value = s.volume;
  }

  Future<void> refreshAccount() async {
    try {
      final a = await lib.account();
      if (account.value?.userId != a?.userId || a == null) {
        myPlaylists.value = const [];
        likedIds.value = const {};
      }
      account.value = a;
      if (a == null) return;
      await Future.wait([
        lib.userPlaylists(userId: a.userId).then((lists) {
          if (account.value?.userId == a.userId) myPlaylists.value = lists;
        }),
        lib.likedSongIds(userId: a.userId).then((ids) {
          if (account.value?.userId == a.userId) likedIds.value = ids.inner.toSet();
        }),
      ]);
    } catch (e) {
      debugPrint('refreshAccount: $e');
    }
  }

  Future<void> logout() async {
    await lib.logout();
    await refreshAccount();
  }

  // ---------- 播放控制 ----------

  Future<void> playSongs(List<SongItem> songs, int index) async {
    if (songs.isEmpty) return;
    await pb.playSongs(ids: Int64List.fromList(songs.map((s) => s.id).toList()), index: index);
  }

  /// 清掉唯一队列及其持久化快照，停止播放。
  Future<void> clearQueue() async {
    await pb.playSongs(ids: Int64List.fromList([]), index: 0);
    nowPlayingOpen.value = false;
    await _syncSnapshot();
  }

  /// 从首页或侧栏直接启动心动推荐，合并连续点击。
  Future<void> startHeartbeat() async {
    if (startingHeartbeat.value) return;
    startingHeartbeat.value = true;
    try {
      final liked = myPlaylists.value.where((p) => p.specialType == 5).firstOrNull;
      final userId = account.value?.userId;
      final created = myPlaylists.value.where(
        (p) => p.creatorId == userId && !p.subscribed && p.specialType == 0 && p.trackCount > 0,
      );
      await lib.heartbeatMode(
        likedPlaylistId: liked?.id ?? 0,
        likedIds: Int64List.fromList(likedIds.value.toList()),
        createdPlaylistIds: Int64List.fromList(created.map((p) => p.id).toList()),
      );
      await _syncSnapshot();
      if (heartbeat.value) nowPlayingOpen.value = true;
    } catch (e) {
      notify('心动模式开启失败：${friendlyError(e)}');
    } finally {
      startingHeartbeat.value = false;
    }
  }

  /// 对整张列表应用均衡或完全随机调度，由核心选出首曲。
  Future<void> playShuffled(List<SongItem> songs, {bool random = false}) async {
    if (songs.isEmpty) return;
    mode.value = random ? PlayOrder.random : PlayOrder.shuffle;
    try {
      await playSongs(songs, random ? -3 : -1);
    } catch (_) {
      await _syncSnapshot();
      rethrow;
    }
  }

  /// 播客按节目顺序播放，不改变音乐播放模式。
  Future<void> playOrdered(List<SongItem> songs) => playSongs(songs, -2);

  /// 播放整张列表时沿用当前播放模式。
  Future<void> playAll(List<SongItem> songs) => switch (mode.value) {
    PlayOrder.shuffle => playShuffled(songs),
    PlayOrder.random => playShuffled(songs, random: true),
    _ => playSongs(songs, 0),
  };

  Future<void> toggleLike(SongItem s) async {
    if (account.value == null) {
      notify('登录后才能收藏歌曲');
      return;
    }
    final before = likedIds.value;
    final liked = before.contains(s.id);
    likedIds.value = liked ? ({...before}..remove(s.id)) : {...before, s.id};
    try {
      await lib.likeSong(id: s.id, like: !liked);
    } catch (e) {
      likedIds.value = before;
      notify('操作失败：${friendlyError(e)}');
    }
  }

  void cycleMode() {
    if (heartbeat.value) {
      notify('心动模式按推荐顺序播放，点播其他歌曲即可退出');
      return;
    }
    const order = PlayOrder.values;
    final m = order[(order.indexOf(mode.value) + 1) % order.length];
    mode.value = m;
    pb.setMode(mode: m);
  }

  Future<void> pauseIfPlaying() async {
    if (isPlaying) await pb.pause();
  }

  void setVolume(double v) {
    volume.value = v;
    pb.setVolume(volume: v);
  }
}

/// 官方客户端的计数写法：999+ / 1w+ / 10w+ / 100w+
String shortCount(int n) {
  if (n >= 1000000) return '100w+';
  if (n >= 100000) return '10w+';
  if (n >= 10000) return '1w+';
  if (n >= 1000) return '999+';
  return n > 0 ? '$n' : '';
}

/// 把 Rust 侧传来的错误转成给用户看的一句话：去掉 AnyhowException 包装、Caused by 链和调用栈，
/// 网络错误换成说人话的提示。原始内容写在日志里，需要时用 `e.toString()` 拿
String friendlyError(Object e) {
  final full = e.toString();
  final lower = full.toLowerCase();
  if (lower.contains('error sending request') || lower.contains('error decoding response')) {
    if (lower.contains('dns error') || lower.contains('lookup address') || lower.contains('name resolution')) {
      return '无法解析服务器地址，请检查网络';
    }
    if (lower.contains('timed out') || lower.contains('timeout')) return '网络连接超时，请稍后重试';
    if (lower.contains('connection refused') || lower.contains('tunnel') || lower.contains('proxy')) {
      return '无法连接服务器，请检查网络或代理设置';
    }
    if (lower.contains('certificate') || lower.contains('tls')) return '安全连接失败，请检查系统时间或代理设置';
    if (lower.contains('error decoding response')) return '服务器返回的数据无法识别，请稍后重试';
    return '网络连接失败，请检查网络后重试';
  }
  var t = full;
  const prefix = 'AnyhowException(';
  if (t.startsWith(prefix)) t = t.substring(prefix.length);
  t = t.split('\n').first.trim();
  if (t.endsWith(')') && !t.contains('(')) t = t.substring(0, t.length - 1);
  // 「api error 405: 操作过于频繁」这类只留冒号后的说明
  final m = RegExp(r'^api error -?\d+: (.+)$').firstMatch(t);
  t = m?.group(1) ?? t;
  return t.length > 120 ? '${t.substring(0, 120)}…' : t;
}
