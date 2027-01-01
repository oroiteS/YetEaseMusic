import 'package:flutter/material.dart';

/// 统一系统返回和内容区导航，抽屉、播放页优先于内容页关闭。
class AppBackScope extends StatelessWidget {
  const AppBackScope({super.key, required this.scaffold, required this.playerOpen, required this.child});

  final GlobalKey<ScaffoldState> scaffold;
  final ValueNotifier<bool> playerOpen;
  final Widget child;

  /// 按可见层级处理一次返回，根页面交给系统处理。
  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: Listenable.merge([Nav.canPop, playerOpen]),
    child: child,
    builder: (context, child) => PopScope<void>(
      canPop: !playerOpen.value && !Nav.canPop.value,
      onPopInvokedWithResult: (didPop, _) {
        if (didPop) return;
        final state = scaffold.currentState;
        if (state != null && state.isEndDrawerOpen) {
          state.closeEndDrawer();
        } else if (state != null && state.isDrawerOpen) {
          state.closeDrawer();
        } else if (playerOpen.value) {
          playerOpen.value = false;
        } else {
          Nav.back();
        }
      },
      child: child!,
    ),
  );
}

/// 侧栏和页面内的入口都保留访问路径，顶栏和系统返回共用此栈。
class Nav {
  static final key = GlobalKey<NavigatorState>();
  static final location = ValueNotifier<String>('home');
  static final canPop = ValueNotifier(false);

  static Route<void> _route(String name, Widget page) => PageRouteBuilder(
    settings: RouteSettings(name: name),
    transitionDuration: const Duration(milliseconds: 180),
    reverseTransitionDuration: const Duration(milliseconds: 140),
    pageBuilder: (_, _, _) => page,
    transitionsBuilder: (_, a, _, child) => FadeTransition(
      opacity: CurvedAnimation(parent: a, curve: Curves.easeOut),
      child: SlideTransition(
        position: Tween(
          begin: const Offset(0, 0.015),
          end: Offset.zero,
        ).animate(CurvedAnimation(parent: a, curve: Curves.easeOutCubic)),
        child: child,
      ),
    ),
  );

  /// 仅供演示流程重置导航栈。
  static void root(String name, Widget page) {
    key.currentState?.pushAndRemoveUntil(_route(name, page), (_) => false);
  }

  static void push(String name, Widget page) {
    if (location.value == name) return;
    key.currentState?.push(_route(name, page));
  }

  static void back() => key.currentState?.maybePop();
}

class NavObserver extends NavigatorObserver {
  void _update(Route<dynamic>? r) {
    final name = r?.settings.name;
    if (name != null) Nav.location.value = name;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      Nav.canPop.value = Nav.key.currentState?.canPop() ?? false;
    });
  }

  @override
  void didPush(Route<dynamic> route, Route<dynamic>? previousRoute) => _update(route);

  @override
  void didPop(Route<dynamic> route, Route<dynamic>? previousRoute) => _update(previousRoute);

  @override
  void didRemove(Route<dynamic> route, Route<dynamic>? previousRoute) => _update(previousRoute);

  @override
  void didReplace({Route<dynamic>? newRoute, Route<dynamic>? oldRoute}) => _update(newRoute);
}
