import 'package:app/src/rust/api/types.dart';
import 'package:app/state.dart';
import 'package:app/theme.dart';
import 'package:app/ui/queue_panel.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

/// 手机窄屏和放大字体下始终显示当前播放模式。
void main() {
  testWidgets('空队列与心动模式分别展示，心动模式不显示曲目', (t) async {
    final app = AppState.I;
    addTearDown(() {
      app.heartbeat.value = false;
      app.queue.value = const [];
    });
    await t.pumpWidget(MaterialApp(theme: buildTheme(Brightness.light), home: const QueuePanel()));
    expect(find.text('当前没有播放队列'), findsOneWidget);
    app.queue.value = const [
      SongItem(
        id: 1,
        name: '测试曲目',
        artists: [],
        albumId: 1,
        albumName: '',
        durationMs: 30000,
        vip: false,
        local: false,
      ),
    ];
    await t.pump();
    expect(find.byTooltip('清空队列'), findsOneWidget);
    expect(find.text('测试曲目'), findsOneWidget);
    app.heartbeat.value = true;
    await t.pump();
    expect(find.text('心动模式'), findsOneWidget);
    expect(find.text('测试曲目'), findsNothing);
    expect(find.text('播放列表'), findsNothing);
  });

  testWidgets('窄屏队列显示五种播放模式且不溢出', (t) async {
    t.view.devicePixelRatio = 1;
    t.view.physicalSize = const Size(320, 640);
    addTearDown(t.view.reset);
    final mode = AppState.I.mode;
    addTearDown(() => mode.value = PlayOrder.sequential);
    await t.pumpWidget(
      MaterialApp(
        theme: buildTheme(Brightness.light),
        home: const MediaQuery(
          data: MediaQueryData(textScaler: TextScaler.linear(1.3)),
          child: QueuePanel(),
        ),
      ),
    );
    for (final entry in {
      PlayOrder.sequential: '顺序播放',
      PlayOrder.repeatAll: '列表循环',
      PlayOrder.repeatOne: '单曲循环',
      PlayOrder.shuffle: '均衡随机',
      PlayOrder.random: '完全随机',
    }.entries) {
      mode.value = entry.key;
      await t.pump();
      expect(find.text(entry.value).hitTestable(), findsOneWidget);
      expect(t.takeException(), isNull);
    }
  });
}
