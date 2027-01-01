import 'package:app/src/rust/api/types.dart';
import 'package:app/src/rust/frb_generated.dart';
import 'package:app/state.dart';
import 'package:app/theme.dart';
import 'package:app/ui/nav.dart';
import 'package:app/ui/pages/home_page.dart';
import 'package:flutter/material.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart' show Int64List;
import 'package:flutter_test/flutter_test.dart';

/// 用内存数据模拟首页和播放服务，不连接账号或音源。
class _HomeApi extends Fake implements RustLibApi {
  bool heartbeat = false;

  /// 首页不需要填入额外的歌单卡片。
  @override
  Future<List<PlaylistItem>> crateApiLibraryRecommendPlaylists({required int limit}) async => [];

  /// 返回空分类，避免测试依赖线上数据。
  @override
  Future<List<CategoryItem>> crateApiLibraryPlaylistCategories() async => [];

  /// 歌单广场首屏无更多内容。
  @override
  Future<(List<PlaylistItem>, int)> crateApiLibraryTopPlaylists({
    required String category,
    required int offset,
  }) async => (<PlaylistItem>[], 0);

  /// 排行榜返回空列表。
  @override
  Future<List<PlaylistItem>> crateApiLibraryToplists() async => [];

  /// 模拟无红心歌曲时的心动请求，确认首页按钮可直接启动。
  @override
  Future<void> crateApiLibraryHeartbeatMode({
    required int likedPlaylistId,
    required Int64List likedIds,
    required Int64List createdPlaylistIds,
  }) async {
    expect(likedPlaylistId, 0);
    expect(likedIds.inner, isEmpty);
    expect(createdPlaylistIds.inner, [11]);
    heartbeat = true;
  }

  /// 清空操作必须发送一个空列表。
  @override
  Future<void> crateApiPlaybackPlaySongs({required Int64List ids, required int index}) async {
    expect(ids.inner, isEmpty);
    heartbeat = false;
  }

  /// 只返回模式标记，不暴露推荐列表。
  @override
  Future<PlayerSnapshot> crateApiPlaybackSnapshot() async => PlayerSnapshot(
    state: heartbeat ? PlayerState.playing : PlayerState.stopped,
    positionMs: 0,
    durationMs: 0,
    volume: 1,
    mode: PlayOrder.sequential,
    queue: const [],
    heartbeat: heartbeat,
  );
}

/// 验证小屏点击嵌套的心动按钮不会误开每日推荐详情。
void main() {
  testWidgets('心动模式直接进入播放页，清空后退出', (t) async {
    final api = _HomeApi();
    RustLib.initMock(api: api);
    final app = AppState.I;
    app.account.value = const AccountInfo(userId: 1, nickname: '测试', vipType: 0);
    // 仅应选中自己新建的非空歌单，排除收藏、其他用户和空歌单。
    app.myPlaylists.value = [
      for (final id in [11, 12, 13, 14])
        PlaylistItem(
          id: id,
          name: '测试歌单',
          trackCount: id == 14 ? 0 : 10,
          playCount: 0,
          creatorId: id == 13 ? 2 : 1,
          subscribed: id == 12,
          specialType: 0,
        ),
    ];
    t.view.devicePixelRatio = 1;
    t.view.physicalSize = const Size(360, 720);
    addTearDown(t.view.reset);
    await t.pumpWidget(
      MaterialApp(
        theme: buildTheme(Brightness.light),
        home: Scaffold(
          body: Navigator(
            key: Nav.key,
            observers: [NavObserver()],
            onGenerateRoute: (_) => MaterialPageRoute(
              settings: const RouteSettings(name: 'home'),
              builder: (_) => const HomePage(),
            ),
          ),
        ),
      ),
    );
    await t.pumpAndSettle();
    await t.tap(find.text('心动模式'));
    await t.pumpAndSettle();
    expect(Nav.location.value, 'home');
    expect(app.nowPlayingOpen.value, isTrue);
    expect(app.heartbeat.value, isTrue);
    await app.clearQueue();
    expect(app.nowPlayingOpen.value, isFalse);
    expect(app.heartbeat.value, isFalse);
    await t.pumpWidget(const SizedBox());
  });
}
