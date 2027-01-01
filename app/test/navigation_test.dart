import 'package:app/theme.dart';
import 'package:app/ui/nav.dart';
import 'package:app/ui/shell.dart';
import 'package:app/ui/sidebar.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

/// 在真实顶栏和嵌套导航中验证 Android 返回事件，无需访问线上歌单。
void main() {
  testWidgets('侧栏跳转保留上一页，返回先关闭抽屉和播放页，再逐层出栈', (t) async {
    final scaffold = GlobalKey<ScaffoldState>();
    final open = ValueNotifier(false);
    await t.pumpWidget(
      MaterialApp(
        theme: buildTheme(Brightness.light),
        home: AppBackScope(
          scaffold: scaffold,
          playerOpen: open,
          child: Scaffold(
            key: scaffold,
            endDrawer: const Drawer(child: Text('队列')),
            drawer: const Drawer(child: Text('菜单')),
            body: Column(
              children: [
                const TopBar(),
                NavItem(icon: Icons.music_note, label: '歌单入口', route: 'playlist:2', page: () => const Text('歌单 B')),
                Expanded(
                  child: Navigator(
                    key: Nav.key,
                    observers: [NavObserver()],
                    onGenerateRoute: (_) => MaterialPageRoute(
                      settings: const RouteSettings(name: 'home'),
                      builder: (_) => const Text('首页'),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
    Nav.push('playlist:1', const Text('歌单 A'));
    await t.pumpAndSettle();
    await t.tap(find.text('歌单入口'));
    await t.pumpAndSettle();
    expect(find.text('歌单 B'), findsOneWidget);
    open.value = true;
    scaffold.currentState!.openEndDrawer();
    await t.pumpAndSettle();
    await t.binding.handlePopRoute();
    await t.pumpAndSettle();
    expect(scaffold.currentState!.isEndDrawerOpen, isFalse);
    expect(open.value, isTrue);
    await t.binding.handlePopRoute();
    await t.pumpAndSettle();
    expect(open.value, isFalse);
    expect(Nav.location.value, 'playlist:2');
    expect(Nav.canPop.value, isTrue);
    await t.tap(find.byIcon(Icons.chevron_left_rounded));
    // 桌面标题栏会等待双击最大化的手势窗口。
    await t.pump(const Duration(milliseconds: 350));
    await t.pumpAndSettle();
    expect(Nav.location.value, 'playlist:1');
    expect(find.text('歌单 A'), findsOneWidget);
    scaffold.currentState!.openDrawer();
    await t.pumpAndSettle();
    await t.binding.handlePopRoute();
    await t.pumpAndSettle();
    expect(scaffold.currentState!.isDrawerOpen, isFalse);
    expect(Nav.location.value, 'playlist:1');
    await t.binding.handlePopRoute();
    await t.pumpAndSettle();
    expect(find.text('首页'), findsOneWidget);
    expect(Nav.canPop.value, isFalse);
    expect(await t.binding.handlePopRoute(), isFalse);
  });
}
