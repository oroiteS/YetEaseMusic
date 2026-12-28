import 'package:app/src/rust/api/types.dart';
import 'package:app/state.dart';
import 'package:app/theme.dart';
import 'package:app/ui/queue_panel.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

/// 手机窄屏和放大字体下始终显示当前播放模式。
void main() {
  testWidgets('窄屏队列显示四种播放模式且不溢出', (t) async {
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
      PlayOrder.shuffle: '随机播放',
    }.entries) {
      mode.value = entry.key;
      await t.pump();
      expect(find.text(entry.value).hitTestable(), findsOneWidget);
      expect(t.takeException(), isNull);
    }
  });
}
