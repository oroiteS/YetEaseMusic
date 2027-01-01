<div align="center">

<img src="doc/logo.svg" width="96" alt="YetEase Music">

# YetEase Music

**一个快、干净、好看的网易云音乐第三方客户端**

Rust 原生内核 × Flutter 自绘界面 · 支持 Linux、Windows、macOS、Android 与命令行

[English](README.en.md) · [技术文档](doc/architecture.md) · [从源码构建](doc/building.md)

![Linux](https://img.shields.io/badge/Linux-可用-2ea44f?logo=linux&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-可用-2ea44f?logo=windows&logoColor=white)
![macOS](https://img.shields.io/badge/macOS-可用-2ea44f?logo=apple&logoColor=white)
![Android](https://img.shields.io/badge/Android-可用-2ea44f?logo=android&logoColor=white)
![CLI](https://img.shields.io/badge/命令行-可用-2ea44f?logo=gnometerminal&logoColor=white)
![License](https://img.shields.io/badge/license-MIT-blue)

<img src="doc/screenshots/now-playing.webp" alt="播放页：封面取色背景、黑胶唱片与双语逐行歌词">

</div>

---

## 为什么做它

网易云官方从没认真照顾过这些地方：

- **Linux**：官方原生版停在 2019 年的 1.2.1，现在已经无法联网播放；
- **Windows 平板**：只有为鼠标设计的桌面版，触屏用起来别扭；
- **Android**：官方客户端体积臃肿、广告与社区信息流过多；
- **终端**：根本没有。

YetEase 想把这些空白补上：**一套内核，多个界面，每一端都像是为它原生打造的。**

## 亮点

### ⚡ 原生的速度

解码、缓存、网络请求、歌词解析全部跑在 **Rust** 里。播放内核单独运行时常驻内存约 **16 MB**。在线歌曲边下边播，听完就成了离线缓存，再听不费流量。

### 🎨 接近原生的质感

界面用 **Flutter** 自绘，参照官方 Windows 版与 iPad 版的布局和细节：

- 播放页从封面取色生成渐变背景，唱片随播放转动、唱臂随暂停抬起；
- 歌词逐行滚动，自带翻译，点哪句跳到哪句；
- 浅色 / 深色主题，界面缩放可调，高分屏下文字和封面都清晰。

### 🧩 一套内核，多端运行

协议、播放、队列、缓存都在共享的 Rust 内核里，界面层只负责"长什么样"。所以：

- 桌面版和命令行版用的是**同一个**播放引擎；
- 移植到新平台只需要做界面，不用重写业务；
- 窄窗口会自动切到紧凑布局，为手机等窄屏设备做好准备。

### 🔒 干净

- **直连网易云官方接口**，不经过任何第三方服务器；
- **没有广告**，没有推广位，没有统计上报；
- 登录信息只保存在你自己的电脑上。

## 截图

<table>
  <tr>
    <td width="50%"><img src="doc/screenshots/home.webp" alt="推荐页"></td>
    <td width="50%"><img src="doc/screenshots/flathub/playlist-dark.png" alt="歌单页（深色）"></td>
  </tr>
  <tr>
    <td align="center">推荐歌单</td>
    <td align="center">歌单详情 · 深色模式</td>
  </tr>
  <tr>
    <td width="50%"><img src="doc/screenshots/search.webp" alt="搜索结果"></td>
    <td width="50%"><img src="doc/screenshots/settings.webp" alt="设置"></td>
  </tr>
  <tr>
    <td align="center">搜索</td>
    <td align="center">设置：音质、海外网络模式、主题与缩放</td>
  </tr>
</table>

<p align="center">
  <img src="doc/screenshots/compact.webp" width="300" alt="紧凑布局"><br>
  <sub>窄窗口自动切换紧凑布局</sub>
</p>

## 功能

| | 状态 |
|---|---|
| 扫码登录，歌单、红心、每日推荐、最近播放与手机端同步 | ✅ |
| 精选 / 歌单广场 / 排行榜，播客，关注 | ✅ |
| 歌单、专辑、歌手页面，歌手名与专辑名一点即达 | ✅ |
| 搜索单曲 / 歌单 / 专辑 / 歌手（滚动加载） | ✅ |
| 红心、心动模式、新建歌单、收藏到歌单 | ✅ |
| 自动保存一个播放队列，重启恢复选曲和顺序，支持插播与清空 | ✅ |
| 顺序播放、列表循环、单曲循环、均衡随机（优先少听的歌）、完全随机 | ✅ |
| 每日推荐按本地日期保存，心动模式结合本机常听歌曲、自建歌单和红心歌曲直接推荐并隐藏列表 | ✅ |
| 边下边播 + 自动缓存（可设上限），标准到 Hi-Res 多档音质 | ✅ |
| 逐字歌词（卡拉 OK 式高亮）、翻译、点击跳转，相似推荐 | ✅ |
| 桌面歌词（透明悬浮、逐字填充、可锁定） | ✅ |
| 歌曲评论（精彩评论 + 最新评论） | ✅ |
| 下载管理（自动写入标签与封面）、本地音乐 | ✅ |
| 系统媒体控制：Linux MPRIS（媒体键、GNOME 顶栏）、Windows SMTC、macOS 正在播放 | ✅ |
| 系统托盘，关闭窗口后继续在后台播放 | ✅ |
| 浅色 / 深色主题、界面缩放、海外网络模式 | ✅ |
| 日志导出（自动脱敏），方便反馈问题 | ✅ |
| 应用内检查更新、查看更新日志、一键更新（保持原安装方式与路径） | ✅ |
| 命令行版与终端界面（`yetease tui`） | ✅ |
| 收藏专辑、关注歌手、收藏歌单¹ | ✅ |
| Android 后台播放、通知栏 / 锁屏控件与蓝牙媒体按键 | ✅ |

✅ 已完成

¹ 收藏歌单需要网易云的易盾人机校验，原生客户端可能被拒，被拒时会明确提示到手机 App 中操作；取消收藏不受影响。

## 平台

| 平台 | 状态 | 说明 |
|---|---|---|
| Linux（x86_64） | ✅ 可用 | 提供 `.deb`、AppImage 与通用压缩包，Ubuntu 22.04 / Debian 12 / Fedora 35 及以上 |
| 命令行 / 终端界面 | ✅ 可用 | 不依赖图形界面，服务器、SSH 上都能用 |
| Windows 10 / 11（含平板） | ✅ 可用 | 安装包与免安装版，由 CI 自动构建 |
| macOS（Intel / Apple 芯片） | ✅ 可用 | 通用 dmg，支持 Homebrew 安装；未签名，首次打开需移除隔离标记 |
| Android | ✅ 可用 | 支持后台播放与媒体按键，由 CI 自动构建固定签名 APK（不支持车机） |

## 开始使用

到 **[Releases](https://github.com/oroiteS/YetEaseMusic/releases/latest)** 下载对应平台的安装包：

| 平台 | 文件 |
|---|---|
| Ubuntu / Debian | `yetease-music_<版本>_amd64.deb`，双击或 `sudo apt install ./yetease-music_*.deb` |
| 任意 Linux（免安装） | `yetease-music-<版本>-x86_64.AppImage`，下载后右键「属性 → 允许作为程序执行」，或 `chmod +x` 后双击运行 |
| 其他 Linux | `yetease-music-<版本>-linux-x86_64.tar.gz`，解压后运行 `./install.sh`，会添加到应用菜单 |
| Windows | `yetease-music-<版本>-windows-x64-setup.exe`（另有免安装版 zip） |
| macOS | `yetease-music-<版本>-macos-universal.dmg` |
| Android | `yetease-music-<版本>-android-universal.apk`（不确定架构就选它） |

装好之后不用再来这里下载：应用会在启动时检查新版本（可在 *设置 → 关于* 里关闭或手动检查），一键下载、校验并按原来的安装方式更新——deb 用 deb 升级，AppImage 原地替换，压缩包装回原目录，Windows 安装版静默升级。macOS 会下载并打开 dmg，Android 会调起系统安装器。

Android 覆盖升级要求新旧 APK 的签名一致，且新版本号更高。首次发布前运行一次 `tools/android/create-release-key.sh` 并备份生成的密钥，后续发布沿用原密钥。发布标签采用递增的 `vX.Y.Z`，其中 Y 和 Z 各为 0 到 99。调试签名或其他发行方签名的安装包无法直接升级到本仓库的正式版。

### macOS（Homebrew）

可以通过个人 Homebrew Tap（[oroiteS/homebrew-tap](https://github.com/oroiteS/homebrew-tap)）安装与更新（要求 macOS 12 Monterey 及以上，Apple Silicon / Intel 通用）：

```bash
brew install --cask oroiteS/tap/yetease-music
xattr -dr com.apple.quarantine "/Applications/YetEase Music.app"
```

> 应用尚未经过 Apple 公证，首次打开前执行一次上面的 `xattr` 命令移除 Gatekeeper 隔离标记即可。

想自己编译，见 **[doc/building.md](doc/building.md)**。

命令行版（deb 里自带，也可以单独下载）：

```bash
yetease login                 # 扫码登录
yetease tui                   # 全屏终端界面
yetease search 晴天            # 搜索
yetease play 晴天 周杰伦        # 搜索并播放第一首
yetease daily --play          # 播放每日推荐
```

## 常见问题

**在海外，或者开了全局代理，歌曲都放不出来？**
网易云会以版权地区为由拒绝海外 IP。打开 *设置 → 网络 → 海外网络模式*（默认开启）即可。

**灰色 / 无版权的歌能听吗？**
不能。YetEase 只使用网易云官方提供的音源，不内置任何第三方音源。

**GNOME 下桌面歌词不能置顶？**
GNOME（Wayland）不允许应用自己置顶窗口。在歌词窗口上按 Alt+Space，选「置顶」即可。X11、Windows、macOS 会自动置顶。

**遇到问题怎么反馈？**
*设置 → 反馈 → 导出日志*，把生成的文件附到 [Issue](https://github.com/oroiteS/YetEaseMusic/issues/new) 里。导出的日志已自动抹掉登录凭据。

**会员歌曲呢？**
登录有会员的账号即可按会员权益播放；未登录或非会员只能播放试听片段。

## 致谢

- [Gloridust/YetEaseMusic](https://github.com/Gloridust/YetEaseMusic)：本项目 fork 自该原仓库，感谢原作者打下的 Rust 内核与 Flutter 界面基础；
- [NeteaseCloudMusicApiEnhanced/api-enhanced](https://github.com/NeteaseCloudMusicApiEnhanced/api-enhanced)：接口协议的事实标准，也是本项目的主要参考；
- [Binaryify/NeteaseCloudMusicApi](https://github.com/Binaryify/NeteaseCloudMusicApi)：这一切的起点；
- [qier222/YesPlayMusic](https://github.com/qier222/YesPlayMusic)：好看的第三方客户端可以长什么样；
- [SPlayer-Dev/ncm-api-rs](https://github.com/SPlayer-Dev/ncm-api-rs)、[two-mountains/ncmapi-rs](https://github.com/two-mountains/ncmapi-rs)：Rust 实现的参考；
- [Symphonia](https://github.com/pdeljanov/Symphonia)、[cpal](https://github.com/RustAudio/cpal)、[flutter_rust_bridge](https://github.com/fzyzcjy/flutter_rust_bridge)、[Flutter](https://flutter.dev)。

## 声明

YetEase Music 是非官方的第三方客户端，与网易公司及网易云音乐没有任何关联。本项目仅供学习与交流，音乐内容的版权归网易云音乐及相应权利人所有。请支持正版，有条件的话开通会员支持创作者。

## 许可

[MIT](LICENSE)
