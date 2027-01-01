import 'dart:async';

import 'package:audio_service/audio_service.dart';
import 'package:audio_session/audio_session.dart';

import 'src/rust/api/playback.dart' as pb;
import 'src/rust/api/types.dart';
import 'state.dart';
import 'theme.dart';

/// Android 媒体会话：把 Rust 播放器的状态同步给系统（通知栏、锁屏、蓝牙与方向盘按键），
/// 系统发来的控制命令转回 Rust。前台服务同时保证切到后台后继续播放。
Future<void> initAndroidMedia() async {
  final handler = await AudioService.init(
    builder: _RustAudioHandler.new,
    config: const AudioServiceConfig(
      androidNotificationChannelId: 'io.github.gloridust.yetease.playback',
      androidNotificationChannelName: '播放控制',
      // 暂停时也保持前台服务，避免 Android 12+ 后台无法重新启动前台服务
      androidStopForegroundOnPause: false,
      androidNotificationIcon: 'mipmap/ic_launcher',
    ),
  );
  final session = await AudioSession.instance;
  await session.configure(const AudioSessionConfiguration.music().copyWith(androidWillPauseWhenDucked: true));
  handler._bind();
  _bindFocus(session);
}

/// 与 Android 音频焦点同步。短暂打断后仅恢复原曲，拔耳机和永久失焦保持暂停。
void _bindFocus(AudioSession session) {
  final app = AppState.I;
  int? interrupted;
  Timer? release;
  var active = false;

  /// 切歌间隙保留焦点，避免每首曲目都与系统重新协商。
  Future<void> syncFocus() async {
    release?.cancel();
    if (app.isPlaying) {
      interrupted = null;
      if (active) return;
      active = true;
      if (!await session.setActive(true)) {
        active = false;
        if (app.isPlaying) {
          await pb.pause();
          app.notify('未取得音频焦点，请重新点击播放');
        }
      }
    } else if (interrupted == null && active) {
      release = Timer(const Duration(seconds: 2), () {
        active = false;
        session.setActive(false);
      });
    }
  }

  session.interruptionEventStream.listen((event) {
    if (event.begin) {
      if (event.type == AudioInterruptionType.unknown) {
        interrupted = null;
        active = false;
        session.setActive(false);
      } else if (app.isPlaying) {
        interrupted = app.current.value?.id;
      }
      if (app.isPlaying) pb.pause();
    } else {
      final id = interrupted;
      interrupted = null;
      if (id != null && id == app.current.value?.id && app.playerState.value == PlayerState.paused) {
        pb.resume();
      }
    }
  });
  session.becomingNoisyEventStream.listen((_) {
    interrupted = null;
    if (app.isPlaying || app.playerState.value == PlayerState.loading) pb.pause();
    syncFocus();
  });
  app.playerState.addListener(syncFocus);
  syncFocus();
}

class _RustAudioHandler extends BaseAudioHandler with SeekHandler {
  void _bind() {
    final app = AppState.I;
    void syncItem() {
      final s = app.current.value;
      if (s == null) {
        mediaItem.add(null);
        return;
      }
      mediaItem.add(
        MediaItem(
          id: '${s.id}',
          title: s.name,
          artist: s.artists.map((a) => a.name).join(' / '),
          album: s.albumName,
          duration: Duration(milliseconds: app.duration.value > 0 ? app.duration.value : s.durationMs),
          artUri: switch (sizedImage(s.coverUrl, 512)) {
            final u? when !u.startsWith('/') => Uri.parse(u),
            final u? => Uri.file(u),
            null => null,
          },
        ),
      );
    }

    void syncState() {
      final st = app.playerState.value;
      final playing = st == PlayerState.playing;
      playbackState.add(
        playbackState.value.copyWith(
          controls: [
            MediaControl.skipToPrevious,
            playing ? MediaControl.pause : MediaControl.play,
            MediaControl.skipToNext,
          ],
          systemActions: const {MediaAction.seek, MediaAction.seekForward, MediaAction.seekBackward},
          androidCompactActionIndices: const [0, 1, 2],
          processingState: switch (st) {
            PlayerState.loading => AudioProcessingState.loading,
            PlayerState.stopped => app.current.value == null ? AudioProcessingState.idle : AudioProcessingState.ready,
            _ => AudioProcessingState.ready,
          },
          playing: playing,
          updatePosition: Duration(milliseconds: app.position.value),
          speed: 1.0,
        ),
      );
    }

    app.current.addListener(syncItem);
    app.current.addListener(syncState);
    app.duration.addListener(syncItem);
    app.playerState.addListener(syncState);
    // 位置只在跳转后同步，平时系统按 speed 自行推算
    var last = 0;
    app.position.addListener(() {
      final p = app.position.value;
      if ((p - last).abs() > 2000) syncState();
      last = p;
    });
    syncItem();
    syncState();
  }

  @override
  Future<void> play() => pb.resume();

  @override
  Future<void> pause() => pb.pause();

  @override
  Future<void> stop() => pb.pause();

  @override
  Future<void> skipToNext() => pb.next();

  @override
  Future<void> skipToPrevious() => pb.previous();

  @override
  Future<void> seek(Duration position) => pb.seek(positionMs: position.inMilliseconds);
}
