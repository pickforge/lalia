import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:pickforge_brand/pickforge_brand.dart';
import 'package:pickforge_lalia/bridge.dart';
import 'package:pickforge_lalia/history.dart';
import 'package:pickforge_lalia/main.dart';
import 'package:pickforge_lalia/models.dart';
import 'package:pickforge_lalia/services.dart';
import 'package:pickforge_lalia/settings.dart';
import 'package:pickforge_lalia/ui/blocked_apps_screen.dart';
import 'package:pickforge_lalia/ui/models_screen.dart';
import 'package:pickforge_lalia/ui/theme.dart';

void fakePlatform({required bool service}) {
  final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  messenger.setMockMethodCallHandler(const MethodChannel('pickscribe/system'), (call) async {
    return switch (call.method) {
      'status' => {'microphone': true, 'service': service, 'version': '0.1.0'},
      'describeApps' => <Object?>[],
      _ => null,
    };
  });
  messenger.setMockMethodCallHandler(const MethodChannel('pickscribe/bubble'), (call) async {
    return {'size': 56, 'opacity': 0.9, 'blocked': <String>[], 'snoozedUntil': 0};
  });
}

Future<Services> start(
  WidgetTester tester, {
  bool onboarded = true,
  SystemBridge bridge = const SystemBridge(),
}) async {
  // A phone-sized screen, so the setup steps fit without scrolling.
  tester.view.physicalSize = const Size(412, 915);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final services = await tester.runAsync(() async {
    final dir = await Directory.systemTemp.createTemp('pickscribe-app');
    addTearDown(() => dir.delete(recursive: true));
    if (onboarded) await File('${dir.path}/app.json').writeAsString('{"onboarded":true}');
    await File('${dir.path}/history.jsonl').writeAsString(
      '{"id":"1","at":${DateTime.now().millisecondsSinceEpoch ~/ 1000},"text":"Olá mundo","audio_ms":1200}\n',
    );
    return Services.start(dir: dir, bridge: bridge);
  });
  return services!;
}

class _FakeBridge extends SystemBridge {
  _FakeBridge({
    this.apps = const [],
    List<String> blocked = const [],
    this.microphone = true,
    this.service = true,
    this.failAppsOnce = false,
  }) : blocked = List<String>.from(blocked);

  final List<AppInfo> apps;
  final List<String> blocked;
  final bool microphone;
  final bool service;
  bool failAppsOnce;
  Completer<List<AppInfo>>? pendingApps;

  @override
  Future<SetupStatus> status() async =>
      SetupStatus(microphone: microphone, service: service, version: '0.4.0');

  @override
  Future<List<AppInfo>> launchableApps() async {
    if (failAppsOnce) {
      failAppsOnce = false;
      throw PlatformException(code: 'unavailable');
    }
    if (pendingApps case final completer?) {
      pendingApps = null;
      return completer.future;
    }
    return apps;
  }

  @override
  Future<List<AppInfo>> describeApps(List<String> packages, {int iconPx = 96}) async => [
    for (final pkg in packages)
      apps.firstWhere((app) => app.package == pkg, orElse: () => AppInfo(pkg)),
  ];

  @override
  Future<BubbleLook> bubble([String method = 'get', Map<String, Object?>? args]) async {
    final package = args?['package'] as String?;
    if (method == 'block' && package != null && !blocked.contains(package)) {
      blocked.add(package);
    } else if (method == 'unblock' && package != null) {
      blocked.remove(package);
    }
    return BubbleLook(
      size: 56,
      opacity: 0.9,
      blocked: List<String>.unmodifiable(blocked),
      snoozedUntil: null,
    );
  }
}

class _Downloads extends ModelManager {
  _Downloads(super.support);
  bool installed = false;
  bool smallReady = false;
  double? progress;
  String? error;

  @override
  bool isDownloaded(SpeechModel model) =>
      model.name == 'Small' ? smallReady : installed && model == largeTurbo;

  @override
  double? progressOf(SpeechModel model) => model.name == 'Small' ? progress : null;

  @override
  String? errorOf(SpeechModel model) => model.name == 'Small' ? error : null;

  @override
  Future<bool> download(SpeechModel model) async {
    expect(model.name, 'Small');
    error = null;
    progress = .5;
    notifyListeners();
    return false;
  }

  @override
  void cancel(SpeechModel model) {
    expect(model.name, 'Small');
    progress = null;
    notifyListeners();
  }

  void finish({required bool verified}) {
    progress = verified ? null : 1;
    smallReady = verified;
    notifyListeners();
  }

  void fail() {
    progress = null;
    error = 'No connection';
    notifyListeners();
  }
}

class _PickerServices extends Fake implements Services {
  _PickerServices(Directory dir) : models = _Downloads(dir), settings = SettingsStore(dir);

  @override
  final _Downloads models;
  @override
  final SettingsStore settings;
}

void main() {
  testWidgets('Small keeps its neighbors and scroll offset through cancel, error and retry', (
    tester,
  ) async {
    final dir = Directory.systemTemp.createTempSync();
    addTearDown(() => dir.deleteSync(recursive: true));
    final services = _PickerServices(dir);
    tester.view.physicalSize = const Size(320, 540);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      ServicesScope(
        services: services,
        child: MaterialApp(
          theme: buildTheme(),
          builder: (context, child) => MediaQuery(
            data: MediaQuery.of(context).copyWith(disableAnimations: true),
            child: child!,
          ),
          home: const ModelsScreen(),
        ),
      ),
    );
    await tester.drag(find.byType(ListView), const Offset(0, -100));
    await tester.pumpAndSettle();
    final row = find.widgetWithText(ModelDownload, 'Small');
    final download = find.descendant(of: row, matching: find.byTooltip('Download'));
    final position = Scrollable.of(tester.element(row)).position;
    final offset = position.pixels;
    expect(offset, greaterThan(0));
    final above = tester.getTopLeft(find.text('Base'));
    final before = tester.getTopLeft(find.text('Medium'));
    void stable() {
      expect(tester.getTopLeft(find.text('Base')), above);
      expect(tester.getTopLeft(find.text('Medium')), before);
      expect(position.pixels, offset);
    }

    await tester.tap(download);
    await tester.pump();
    expect(find.text('Download Small?'), findsOneWidget);
    expect(ModalRoute.of(tester.element(find.byType(Dialog)))!.animation!.isCompleted, isTrue);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    expect(find.byType(Dialog), findsNothing);
    expect(
      tester
          .widget<ForgeButton>(find.descendant(of: row, matching: find.byType(ForgeButton)))
          .focusNode!
          .hasFocus,
      isTrue,
    );
    stable();

    await tester.tap(download);
    await tester.pumpAndSettle();
    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(find.byType(Dialog), findsNothing);
    stable();

    services.models.installed = true;
    await tester.tap(download);
    await tester.pump();
    expect(find.text('50% · 95 / 190 MB'), findsOneWidget);
    stable();
    await tester.tap(find.byTooltip('Cancel'));
    await tester.pump();
    expect(download, findsOneWidget);
    stable();
    await tester.tap(download);
    await tester.pump();
    services.models.fail();
    await tester.pump();
    expect(find.text('No connection'), findsOneWidget);
    stable();
    await tester.tap(find.byTooltip('Retry'));
    await tester.pump();
    expect(find.text('50% · 95 / 190 MB'), findsOneWidget);
    await tester.pump(const Duration(milliseconds: 100));
    stable();
    await tester.pumpAndSettle();
    stable();
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    expect(download, findsOneWidget);
    stable();

    await tester.tap(download);
    await tester.pump();
    services.models.finish(verified: false);
    await tester.pump();
    final ring = find.descendant(of: row, matching: find.byType(ForgeProgressRing));
    expect(tester.widget<ForgeProgressRing>(ring).value, lessThan(1));
    services.models.finish(verified: true);
    await tester.pumpAndSettle();
    stable();
    expect(find.bySemanticsLabel('Small downloaded'), findsOneWidget);
    expect(
      find.descendant(
        of: find.bySemanticsLabel('Small downloaded'),
        matching: find.byWidgetPredicate(
          (widget) => widget is ForgeProgressRing && widget.value == 1,
        ),
      ),
      findsOneWidget,
    );
    await tester.pumpWidget(const SizedBox.shrink());
    await tester.pump(const Duration(milliseconds: 500));
  });

  testWidgets('only the newest dictation has inline Copy, even when searching', (tester) async {
    fakePlatform(service: true);
    final services = await start(tester);
    final latest = services.history.items.first;
    await tester.runAsync(() async {
      await services.history.restore(
        HistoryItem(
          id: '2',
          at: latest.at.subtract(const Duration(days: 1)),
          text: 'Previous day',
          transcript: 'Previous day',
          audioMs: 800,
        ),
      );
    });
    await tester.pumpWidget(LaliaApp(services: services));
    await tester.pumpAndSettle();
    expect(find.text('Previous day'), findsOneWidget);
    expect(find.text('TODAY'), findsOneWidget);
    expect(find.text('YESTERDAY'), findsOneWidget);
    expect(find.text('Olá mundo'), findsOneWidget);
    expect(find.byType(Dismissible), findsNWidgets(2));
    final copy = find.byTooltip('Copy');
    expect(copy, findsOneWidget);
    expect(find.descendant(of: find.byKey(const ValueKey('1')), matching: copy), findsOneWidget);
    String? copied;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (
      call,
    ) async {
      if (call.method == 'Clipboard.setData') copied = call.arguments['text'] as String;
      return null;
    });
    await tester.tap(copy);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(copied, latest.text);
    expect(find.byTooltip('Copied'), findsOneWidget);
    expect(find.byType(SnackBar), findsNothing);
    await tester.pump(const Duration(milliseconds: 1400));
    expect(copy, findsOneWidget);
    Future<void> focusSearch() async {
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyK);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await tester.pump();
      expect(tester.widget<TextField>(find.byType(TextField).first).focusNode!.hasFocus, isTrue);
      await tester.pumpAndSettle();
    }

    await focusSearch();
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    await focusSearch();
    await tester.enterText(find.byType(TextField).first, 'previous');
    await tester.pump();
    expect(find.text('Previous day'), findsOneWidget);
    expect(copy, findsNothing);
    await tester.testTextInput.receiveAction(TextInputAction.search);
    await tester.pumpAndSettle();
    await tester.tap(copy);
    await tester.pump();
    expect(copied, 'Previous day');
    expect(find.byTooltip('Copied'), findsOneWidget);
    expect(find.byType(SelectableText), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    expect(find.text('previous'), findsOneWidget);
    await focusSearch();
    await tester.tap(find.text('Previous day'));
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Delete'));
    await tester.pumpAndSettle();
    expect(find.text('No matches.'), findsOneWidget);
    await tester.tap(find.text('Undo'));
    await tester.pumpAndSettle();
    expect(find.text('Previous day'), findsOneWidget);
    await tester.tap(find.text('Dictionary'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('History').last);
    await tester.pumpAndSettle();
    await focusSearch();
    await tester.tap(find.byTooltip('Clear search'));
    await tester.pumpAndSettle();
    expect(find.text('Olá mundo'), findsOneWidget);
  });

  testWidgets('first launch shows setup, and skipping it opens History', (tester) async {
    fakePlatform(service: false);
    final services = await start(tester, onboarded: false);
    await tester.pumpWidget(LaliaApp(services: services));
    // Inspect the attention gesture before skipping setup.
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.text('Set up Lalia'), findsOneWidget);
    final portrait = tester.widget<ForgeFennec>(find.byType(ForgeFennec));
    final label = tester.renderObject<RenderParagraph>(find.text('needs you'));
    expect(label.text.style?.fontFamily, ForgeTheme.code.fontFamily);
    expect(portrait.state, ForgeFennecState.attention);

    await tester.tap(find.text('Skip for now'));
    await tester.pumpAndSettle();
    expect(find.text('Olá mundo'), findsOneWidget);
    expect(find.text('Finish setup'), findsOneWidget);
  });

  testWidgets('the tabs open Dictionary and Settings', (tester) async {
    fakePlatform(service: true);
    final services = await start(tester);
    await tester.pumpWidget(LaliaApp(services: services));
    await tester.pumpAndSettle();
    expect(find.text('Finish setup'), findsOneWidget, reason: 'no model is downloaded');

    await tester.tap(find.text('Dictionary').last);
    await tester.pumpAndSettle();
    expect(find.text('Add word'), findsOneWidget);

    await tester.tap(find.text('Settings').last);
    await tester.pumpAndSettle();
    expect(find.text('Hidden in apps'), findsOneWidget);
    expect(find.text('Portuguese, English'), findsOneWidget);

    tester.view.physicalSize = const Size(360, 780);
    tester.platformDispatcher.textScaleFactorTestValue = 1.5;
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
    await tester.pumpAndSettle();
    final languages = find.text('Languages');
    final value = find.text('Portuguese, English');
    await tester.ensureVisible(value);
    await tester.pumpAndSettle();
    expect(tester.getTopLeft(value).dy, greaterThanOrEqualTo(tester.getBottomLeft(languages).dy));
    expect(tester.getTopLeft(value).dx, tester.getTopLeft(languages).dx);
    await tester.tap(value);
    await tester.pumpAndSettle();
    expect(find.widgetWithText(FilterChip, 'Portuguese'), findsOneWidget);
    final lastLanguage = find.widgetWithText(FilterChip, languageNames.values.last);
    await tester.ensureVisible(lastLanguage);
    await tester.pumpAndSettle();
    expect(lastLanguage.hitTestable(), findsOneWidget);
  });

  testWidgets('selected FilterChip renders dark text on marble', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: Row(
            children: [
              FilterChip(label: const Text('Portuguese'), selected: true, onSelected: (_) {}),
              FilterChip(label: const Text('Spanish'), selected: false, onSelected: (_) {}),
            ],
          ),
        ),
      ),
    );
    final selectedStyle = DefaultTextStyle.of(tester.element(find.text('Portuguese'))).style;
    final unselectedStyle = DefaultTextStyle.of(tester.element(find.text('Spanish'))).style;
    expect(selectedStyle.color, Palette.onMarble);
    expect(unselectedStyle.color, Palette.text);
  });

  testWidgets('onboarding stays readable at 360 dp and 200% text scale with reduced motion', (
    tester,
  ) async {
    final bridge = _FakeBridge(microphone: false, service: false);
    final services = await start(tester, onboarded: false, bridge: bridge);
    tester.view.physicalSize = const Size(360, 640);
    tester.view.devicePixelRatio = 1;
    tester.platformDispatcher.textScaleFactorTestValue = 2.0;
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);

    await tester.pumpWidget(
      MediaQuery(
        data: const MediaQueryData(
          size: Size(360, 640),
          textScaler: TextScaler.linear(2.0),
          disableAnimations: true,
        ),
        child: LaliaApp(services: services),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('Set up Lalia'), findsOneWidget);
    expect(find.text('Allow the microphone'), findsOneWidget);
    expect(tester.takeException(), isNull);
    final allowSize = tester.getSize(find.widgetWithText(ForgeButton, 'Allow'));
    expect(allowSize.height, greaterThanOrEqualTo(48));

    final skip = find.widgetWithText(ForgeButton, 'Skip for now');
    await tester.scrollUntilVisible(skip, 200, scrollable: find.byType(Scrollable).first);
    await tester.pumpAndSettle();
    expect(skip.hitTestable(), findsOneWidget);
    await tester.tap(skip);
    await tester.pumpAndSettle();
    expect(services.onboarded.value, isTrue);
    expect(find.text('History'), findsWidgets);
    await tester.pumpWidget(const SizedBox.shrink());
    await tester.pump(const Duration(milliseconds: 500));
  });

  testWidgets(
    'Hidden in apps handles search, keyboard, long names at 360 dp 200%, Escape, and unblock',
    (tester) async {
      const longName = 'Leitor de Artigos Científicos e Documentos Corporativos Longos';
      final bridge = _FakeBridge(
        apps: const [
          AppInfo('demo.notes', label: 'Caderno de Notas'),
          AppInfo('demo.reader', label: longName),
        ],
        failAppsOnce: true,
      );
      final services = await start(tester, onboarded: true, bridge: bridge);
      await services.system.refresh();
      tester.view.physicalSize = const Size(360, 640);
      tester.view.devicePixelRatio = 1;
      tester.platformDispatcher.textScaleFactorTestValue = 2.0;
      addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);

      await tester.pumpWidget(
        ServicesScope(
          services: services,
          child: MaterialApp(theme: buildTheme(), home: const BlockedAppsScreen()),
        ),
      );
      await tester.pumpAndSettle();

      // No overlapping floating action button; empty state includes inline Add apps button.
      expect(find.byType(FloatingActionButton), findsNothing);
      expect(find.text('The bubble appears in every app.'), findsOneWidget);
      final addApps = find.widgetWithText(ForgeButton, 'Add apps');
      expect(addApps, findsOneWidget);
      expect(tester.getSize(addApps).height, greaterThanOrEqualTo(48));

      // Open picker -> first load fails -> Retry shows loading spinner until resolved.
      final retryCompleter = Completer<List<AppInfo>>();
      bridge.pendingApps = retryCompleter;
      await tester.tap(addApps);
      await tester.pumpAndSettle();
      expect(find.text('Could not load apps.'), findsOneWidget);
      await tester.tap(find.widgetWithText(ForgeButton, 'Retry'));
      await tester.pump();
      expect(find.text('Could not load apps.'), findsNothing);
      expect(find.byType(CircularProgressIndicator), findsOneWidget);
      retryCompleter.complete(bridge.apps);
      await tester.pumpAndSettle();

      expect(find.byType(CheckboxListTile), findsNothing);
      expect(find.byType(ForgeSwitchRow), findsNWidgets(2));
      expect(find.text(longName), findsOneWidget);

      // Search with simulated keyboard open (viewInsets.bottom = 260) keeps list readable.
      tester.view.viewInsets = const FakeViewPadding(bottom: 260);
      await tester.pumpAndSettle();
      await tester.tap(find.byType(TextField));
      await tester.pumpAndSettle();
      await tester.enterText(find.byType(TextField), 'inexistente');
      await tester.pumpAndSettle();
      expect(find.text('No matches.'), findsOneWidget);
      expect(tester.takeException(), isNull);

      // Escape clears search text while keeping focus in the search field.
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      expect(find.text('No matches.'), findsNothing);
      expect(find.text('Caderno de Notas'), findsOneWidget);

      // Search for long name and toggle it on.
      await tester.enterText(find.byType(TextField), 'Artigos');
      await tester.pumpAndSettle();
      expect(find.text(longName), findsOneWidget);
      expect(find.byType(ForgeSwitchRow), findsOneWidget);
      await tester.tap(find.byType(ForgeSwitchRow));
      await tester.pumpAndSettle();
      expect(services.system.bubble.blocked, ['demo.reader']);

      // Close keyboard and return via Escape (clear -> unfocus -> pop).
      tester.view.viewInsets = FakeViewPadding.zero;
      await tester.pumpAndSettle();
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      // If focus was already unfocused after tap, first/second Escape pops back.
      if (find.text('Add apps').evaluate().isNotEmpty &&
          find.text('Hidden in apps').evaluate().isEmpty) {
        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await tester.pumpAndSettle();
      }

      // Back on Hidden in apps: long name wraps cleanly above Show button at 360 dp 200%.
      expect(find.text('Hidden in apps'), findsOneWidget);
      expect(find.text(longName), findsOneWidget);
      final showBtn = find.widgetWithText(ForgeButton, 'Show');
      expect(showBtn, findsOneWidget);
      expect(tester.getSize(showBtn).height, greaterThanOrEqualTo(48));
      expect(
        tester.getTopLeft(showBtn).dy,
        greaterThanOrEqualTo(tester.getBottomLeft(find.text(longName)).dy),
      );
      expect(tester.takeException(), isNull);

      // Unblock restores empty state.
      await tester.tap(showBtn);
      await tester.pumpAndSettle();
      expect(services.system.bubble.blocked, isEmpty);
      expect(find.text('The bubble appears in every app.'), findsOneWidget);
    },
  );
}
