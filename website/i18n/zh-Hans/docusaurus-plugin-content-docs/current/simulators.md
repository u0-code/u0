---
title: 模拟器
description: 设备标签页操控 iOS 模拟器和 Android 模拟器，供你和你的智能体使用。
---

# 模拟器

右侧栏的 **设备** 标签页（⌘T，然后按 V）列出线程所在机器上的 iOS 模拟器和 Android 模拟器。你可以：

- **启动** 一个，或将正在运行的 **关机**；
- 逐帧观看它的屏幕；
- 点击它的屏幕来轻点，按住半秒即为长按，在屏幕上拖动即为滑动，用滚轮或触控板滚动它；
- **向其中输入**；
- 按 **主屏幕**（Android 上还有 **返回** 和 **最近任务**）；
- **向左旋转** 或 **向右旋转**；
- 切换为 **深色** 或 **浅色**。

如果什么都没找到，标签页会说明缺少什么；**重新查找** 会再找一次。iOS 缺少 AXe 时，标签页会提供 **安装 AXe**，只有在你按下它后才会运行 `brew install cameroncooke/axe/axe`（AXe 自己给出的安装方式）；完成后 u0 会告诉你，没装上时也会说明原因（例如没有安装 Homebrew）。

## 需要什么 {#what-it-needs}

| 平台 | 需要 |
|---|---|
| iOS | Xcode（`xcrun simctl`）。轻点、手势、旋转、输入、主屏幕和实时屏幕使用 [AXe](https://github.com/cameroncooke/AXe)（`brew install cameroncooke/axe/axe`）；没有它时，启动模拟器会打开 Simulator.app；所选的 Xcode 没有 Simulator.app 时（测试版可能没有），“启动”会说明这一点。 |
| Android | Android SDK 的 `emulator` 和 `adb`，可在 `PATH`、`ANDROID_HOME` 或 `ANDROID_SDK_ROOT` 中，或在 `~/Library/Android/sdk` 中找到。 |

## 给智能体用 {#for-agents}

智能体通过 [u0 的工具](tools-for-agents.md)使用同样的设备：`list_devices`、`device_screen`（屏幕的截图）和 `use_device`（启动、停止、轻点、长按 `press`、从一点 `swipe` 到另一点、朝某一侧 `scroll`、`rotate`、输入、按键、深色或浅色），后者会先询问你。坐标以 `device_screen` 给出的图片像素为单位。

## 设置 {#settings}

**设置 › 模拟器与设备** 按机器设置：

- **使用设备**（`use_devices`）：是否提供设备标签页。
- **智能体可以使用设备**（`agent_devices`）：**每个线程都询问**，或 **关闭**，此时这三个工具都会拒绝。
- **智能体启动设备**（`local_simulators`）：关闭时，`use_device` 拒绝启动设备。
- **同时运行的设备**（`max_simulators`，1 到 4，默认 2）：运行的设备达到这个数时，智能体不能再启动；你仍然可以。
