import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:pickforge_brand/pickforge_brand.dart';

import '../history.dart';
import '../models.dart';
import '../services.dart';
import '../updates.dart';
import 'format.dart';
import 'onboarding_screen.dart';
import 'theme.dart';
import 'widgets.dart';

class HistoryScreen extends StatefulWidget {
  const HistoryScreen({super.key, required this.search});
  final FocusNode search;

  @override
  State<HistoryScreen> createState() => _HistoryScreenState();
}

class _HistoryScreenState extends State<HistoryScreen> {
  final _query = TextEditingController();
  final _scroll = ScrollController();

  @override
  void dispose() {
    _scroll.dispose();
    _query.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    return ListenableBuilder(
      listenable: Listenable.merge([services.history, _query]),
      builder: (context, _) {
        final query = _query.text.trim().toLowerCase();
        final history = services.history.items;
        final items = history
            .where((item) => query.isEmpty || item.text.toLowerCase().contains(query))
            .toList();
        final compact =
            MediaQuery.sizeOf(context).height - MediaQuery.viewInsetsOf(context).bottom < 440;
        return Column(
          children: [
            if (!compact) _header(services),
            if (history.isNotEmpty || _query.text.isNotEmpty)
              _searchField(query.isNotEmpty && items.isNotEmpty ? items.first : null),
            Expanded(
              child: CustomScrollView(
                controller: _scroll,
                keyboardDismissBehavior: ScrollViewKeyboardDismissBehavior.onDrag,
                slivers: [
                  if (compact) SliverToBoxAdapter(child: _header(services)),
                  const SliverToBoxAdapter(child: _StatusBanner()),
                  if (services.updater case final updater?)
                    SliverToBoxAdapter(child: _UpdateBanner(updater)),
                  if (items.isEmpty)
                    SliverFillRemaining(
                      hasScrollBody: false,
                      child: EmptyState(
                        history.isEmpty ? 'Your dictations appear here.' : 'No matches.',
                      ),
                    )
                  else
                    SliverPadding(
                      padding: const EdgeInsets.fromLTRB(16, 0, 16, 24),
                      sliver: SliverList.builder(
                        itemCount: items.length,
                        itemBuilder: (context, index) {
                          final item = items[index];
                          final newDay = index == 0 || !sameDay(items[index - 1].at, item.at);
                          return Column(
                            key: ValueKey(item.id),
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              if (newDay)
                                Padding(
                                  padding: EdgeInsets.fromLTRB(4, index == 0 ? 4 : 16, 4, 8),
                                  child: Text(
                                    dayLabel(item.at, DateTime.now()).toUpperCase(),
                                    style: Theme.of(context).textTheme.labelSmall,
                                  ),
                                ),
                              _HistoryTile(item: item, latest: item.id == history.first.id),
                            ],
                          );
                        },
                      ),
                    ),
                ],
              ),
            ),
          ],
        );
      },
    );
  }

  Widget _searchField(HistoryItem? result) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: ForgeSpacing.lg, vertical: ForgeSpacing.sm),
    child: CallbackShortcuts(
      bindings: {
        const SingleActivator(LogicalKeyboardKey.escape): () {
          if (_query.text.isNotEmpty) {
            _clearSearch();
          } else {
            widget.search.unfocus();
          }
        },
      },
      child: TextField(
        focusNode: widget.search,
        controller: _query,
        textInputAction: TextInputAction.search,
        onChanged: (_) => _scroll.jumpTo(0),
        onSubmitted: (_) {
          if (result != null) _showDetails(context, result);
        },
        decoration: InputDecoration(
          hintText: 'Search history',
          prefixIcon: const Icon(Icons.search_rounded),
          suffixIcon: _query.text.isEmpty
              ? null
              : IconButton(
                  tooltip: 'Clear search',
                  icon: const Icon(Icons.close_rounded),
                  onPressed: _clearSearch,
                ),
        ),
      ),
    ),
  );

  void _clearSearch() {
    _query.clear();
    _scroll.jumpTo(0);
    widget.search.requestFocus();
  }

  Widget _header(Services services) {
    final empty = services.history.items.isEmpty;
    return PageHeader(
      'History',
      actions: [
        if (!empty)
          PopupMenuButton<void>(
            tooltip: 'More',
            icon: const Icon(Icons.more_vert_rounded),
            color: Palette.raised,
            itemBuilder: (context) => [
              PopupMenuItem(
                onTap: () => _confirmClear(services),
                child: const Text('Clear history'),
              ),
            ],
          ),
      ],
    );
  }

  Future<void> _confirmClear(Services services) async {
    final clear = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Clear history?'),
        content: const Text('This deletes every dictation on this phone. It cannot be undone.'),
        actions: [
          ForgeButton(
            scale: ForgeControlScale.original,
            style: ForgeButtonStyle.secondary,
            onPressed: () => Navigator.pop(context, false),
            label: 'Cancel',
          ),
          ForgeButton(
            scale: ForgeControlScale.original,
            style: ForgeButtonStyle.ember,
            onPressed: () => Navigator.pop(context, true),
            label: 'Clear',
          ),
        ],
      ),
    );
    if (clear == true) {
      if (mounted) _query.clear();
      await services.history.clear();
    }
  }
}

class _HistoryTile extends StatefulWidget {
  const _HistoryTile({required this.item, required this.latest});

  final bool latest;
  final HistoryItem item;

  @override
  State<_HistoryTile> createState() => _HistoryTileState();
}

class _HistoryTileState extends State<_HistoryTile> with _CopyFeedback {
  @override
  Widget build(BuildContext context) {
    final item = widget.item;
    return Padding(
      padding: const EdgeInsets.only(bottom: 8),
      child: Dismissible(
        key: ValueKey('dismiss-${item.id}'),
        direction: DismissDirection.endToStart,
        background: Container(
          alignment: Alignment.centerRight,
          padding: const EdgeInsets.only(right: 24),
          decoration: BoxDecoration(
            color: Palette.danger.withValues(alpha: 0.16),
            borderRadius: BorderRadius.circular(20),
          ),
          child: const Icon(Icons.delete_outline_rounded, color: Palette.danger),
        ),
        onDismissed: (_) => _delete(context, item),
        child: SurfaceCard(
          child: InkWell(
            onTap: () => _showDetails(context, item),
            onLongPress: () => copy(item.text),
            child: _content(item),
          ),
        ),
      ),
    );
  }

  Widget _content(HistoryItem item) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: ForgeSpacing.lg, vertical: ForgeSpacing.sm),
    child: Row(
      children: [
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(
                item.text,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(fontSize: 15.5, height: 1.45),
              ),
              const SizedBox(height: ForgeSpacing.xs),
              _Meta(item: item),
            ],
          ),
        ),
        const SizedBox(width: ForgeSpacing.sm),
        if (widget.latest || feedback != null)
          copyButton(item.text)
        else
          const SizedBox(
            width: ForgeSpacing.touchTargetMin,
            child: Icon(Icons.chevron_right_rounded, color: Palette.muted),
          ),
      ],
    ),
  );
}

mixin _CopyFeedback<T extends StatefulWidget> on State<T> {
  Timer? feedback;

  @override
  void dispose() {
    feedback?.cancel();
    super.dispose();
  }

  Future<void> copy(String text) async {
    try {
      await Clipboard.setData(ClipboardData(text: text));
    } on PlatformException {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('Could not copy')));
      }
      return;
    }
    if (!mounted) return;
    feedback?.cancel();
    setState(() {
      feedback = Timer(const Duration(milliseconds: 1400), () => setState(() => feedback = null));
    });
  }

  Widget copyButton(String text) {
    final copied = feedback != null;
    final label = copied ? 'Copied' : 'Copy';
    return Semantics(
      liveRegion: true,
      child: Tooltip(
        message: label,
        excludeFromSemantics: true,
        child: ForgeButton(
          label: label,
          style: ForgeButtonStyle.circle,
          icon: Icon(
            copied ? Icons.check_rounded : Icons.copy_rounded,
            color: copied ? ForgeColors.ember : ForgeColors.marble,
            size: 20,
          ),
          onPressed: () => copy(text),
        ),
      ),
    );
  }
}

class _Meta extends StatelessWidget {
  const _Meta({required this.item});
  final HistoryItem item;

  @override
  Widget build(BuildContext context) {
    final system = ServicesScope.of(context).system;
    const meta = TextStyle(fontFamily: mono, fontSize: 12, color: Palette.faint);
    // A wrap, so large text moves the tag to its own line instead of overflowing.
    return Wrap(
      spacing: 10,
      runSpacing: 6,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: [
        if (item.app != null)
          Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              AppIcon(item.app!, size: 16),
              const SizedBox(width: 8),
              Flexible(
                child: ListenableBuilder(
                  listenable: system,
                  builder: (context, _) => Text(
                    system.app(item.app!)?.name ?? '',
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(fontSize: 12.5, color: Palette.muted),
                  ),
                ),
              ),
            ],
          ),
        Text(clock(item.at), style: meta),
        Text(seconds(item.audioMs), style: meta),
        if (item.delivered == false) const Tag('Not inserted'),
      ],
    );
  }
}

void _delete(BuildContext context, HistoryItem item) {
  final history = ServicesScope.of(context).history;
  history.remove(item.id);
  ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(
      SnackBar(
        content: const Text('Dictation deleted'),
        action: SnackBarAction(label: 'Undo', onPressed: () => history.restore(item)),
      ),
    );
}

void _showDetails(BuildContext context, HistoryItem item) {
  FocusScope.of(context).focusedChild?.unfocus();
  final details = _Details(item: item);
  Navigator.of(context).push(
    MediaQuery.disableAnimationsOf(context)
        ? PageRouteBuilder<void>(
            transitionDuration: Duration.zero,
            reverseTransitionDuration: Duration.zero,
            pageBuilder: (_, _, _) => details,
          )
        : MaterialPageRoute<void>(builder: (_) => details),
  );
}

class _Details extends StatefulWidget {
  const _Details({required this.item});
  final HistoryItem item;

  @override
  State<_Details> createState() => _DetailsState();
}

class _DetailsState extends State<_Details> with _CopyFeedback {
  @override
  Widget build(BuildContext context) {
    final item = widget.item;
    return CallbackShortcuts(
      bindings: {
        const SingleActivator(LogicalKeyboardKey.escape): () => Navigator.maybePop(context),
      },
      child: FocusScope(
        autofocus: true,
        child: Scaffold(
          appBar: AppBar(
            actions: [
              IconButton(
                tooltip: 'Delete',
                icon: const Icon(Icons.delete_outline_rounded),
                onPressed: () {
                  Navigator.pop(context);
                  _delete(context, item);
                },
              ),
              copyButton(item.text),
              const SizedBox(width: ForgeSpacing.sm),
            ],
          ),
          body: SafeArea(
            child: ListView(
              padding: const EdgeInsets.all(ForgeSpacing.inset),
              children: [
                Text(
                  dayLabel(item.at, DateTime.now()),
                  style: Theme.of(context).textTheme.headlineMedium,
                ),
                const SizedBox(height: ForgeSpacing.sm),
                _Meta(item: item),
                const SizedBox(height: ForgeSpacing.xl),
                SelectableText(item.text, style: const TextStyle(fontSize: 17, height: 1.5)),
                if (item.transcript != item.text) ...[
                  const SizedBox(height: ForgeSpacing.xl),
                  Text('WHISPER HEARD', style: Theme.of(context).textTheme.labelSmall),
                  const SizedBox(height: ForgeSpacing.sm),
                  SelectableText(
                    item.transcript,
                    style: const TextStyle(color: Palette.muted, height: 1.45),
                  ),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// Tells why the bubble would not work right now: setup left to do, or a snooze.
class _StatusBanner extends StatelessWidget {
  const _StatusBanner();

  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    return ListenableBuilder(
      listenable: Listenable.merge([services.system, services.settings, services.models]),
      builder: (context, _) {
        final system = services.system;
        if (!system.loaded) return const SizedBox.shrink();
        final model = modelById(services.settings.settings.model);
        final missing = [
          if (!system.status.microphone) 'microphone',
          if (!system.status.service) 'bubble',
          if (model == null || !services.models.isDownloaded(model)) 'model',
        ];
        if (missing.isNotEmpty) {
          return _Banner(
            icon: Icons.error_outline_rounded,
            title: 'Finish setup',
            subtitle: 'Still needed: ${missing.join(', ')}',
            action: 'Open',
            onPressed: () =>
                Navigator.of(context)
                    .push(MaterialPageRoute<void>(builder: (_) => const OnboardingScreen())),
          );
        }
        final now = DateTime.now();
        final snoozed = system.bubble.snoozedUntil;
        if (snoozed != null && snoozed.isAfter(now)) {
          return _Banner(
            icon: Icons.bedtime_outlined,
            title: 'Bubble paused',
            subtitle: 'Hidden ${until(snoozed, now)}',
            action: 'Resume',
            onPressed: system.resume,
          );
        }
        return const SizedBox.shrink();
      },
    );
  }
}

class _UpdateBanner extends StatelessWidget {
  const _UpdateBanner(this.updater);

  final Updater updater;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: updater,
      builder: (context, _) {
        final release = updater.release;
        if (release == null) return const SizedBox.shrink();
        final version = release.version;
        return switch (updater.stage) {
          UpdateStage.none => const SizedBox.shrink(),
          UpdateStage.available => _Banner(
            icon: Icons.system_update_rounded,
            title: 'Update to $version',
            subtitle: '${(release.size / 1e6).round()} MB download',
            action: 'Update',
            onPressed: () => _update(context),
          ),
          UpdateStage.downloading => _Banner(
            icon: Icons.downloading_rounded,
            title: 'Downloading $version',
            subtitle: downloadStatus(updater.progress, release.size),
            progress: pendingProgress(updater.progress),
            action: 'Cancel',
            onPressed: updater.cancel,
          ),
          UpdateStage.installing => _Banner(
            icon: Icons.system_update_rounded,
            title: 'Installing $version',
            progress: 1,
            subtitle: 'Confirm in the Android installer',
            action: 'Open',
            onPressed: updater.update,
          ),
          UpdateStage.failed => _Banner(
            icon: Icons.error_outline_rounded,
            iconColor: Palette.error,
            title: 'Update failed',
            subtitle: updater.error ?? 'The update failed.',
            action: 'Retry',
            onPressed: () => _update(context),
          ),
        };
      },
    );
  }

  Future<void> _update(BuildContext context) async {
    if (await updater.canInstall()) return updater.update();
    if (!context.mounted) return;
    final allow = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Allow updates'),
        content: const Text(
          'Android asks once before Lalia can install its updates. Turn on '
          '"Allow from this source", then come back.',
        ),
        actions: [
          ForgeButton(
            scale: ForgeControlScale.original,
            style: ForgeButtonStyle.secondary,
            onPressed: () => Navigator.of(context).pop(false),
            label: 'Not now',
          ),
          ForgeButton(
            scale: ForgeControlScale.original,
            style: ForgeButtonStyle.primary,
            onPressed: () => Navigator.of(context).pop(true),
            label: 'Open settings',
          ),
        ],
      ),
    );
    if (allow == true) await updater.allowInstalls();
  }
}

class _Banner extends StatelessWidget {
  const _Banner({
    required this.icon,
    required this.title,
    required this.subtitle,
    required this.action,
    required this.onPressed,
    this.iconColor = Palette.ember,
    this.progress,
  });

  final IconData icon;
  final Color iconColor;
  final String title;
  final String subtitle;
  final String action;
  final VoidCallback onPressed;

  /// Only verified downloads show the completed ring.
  final double? progress;

  @override
  Widget build(BuildContext context) {
    final heading = Semantics(
      liveRegion: true,
      child: Text(title, style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w600)),
    );
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 4, 16, 16),
      child: SurfaceCard(
        color: Palette.emberWash,
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 12, 8, 12),
          child: Row(
            children: [
              if (progress == null)
                Icon(icon, color: iconColor)
              else
                ExcludeSemantics(child: ForgeProgressRing(value: progress!)),
              const SizedBox(width: 14),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    heading,
                    const SizedBox(height: 2),
                    Text(subtitle, style: const TextStyle(fontSize: 13, color: Palette.muted)),
                  ],
                ),
              ),
              const SizedBox(width: ForgeSpacing.sm),
              ForgeButton(
                scale: ForgeControlScale.original,
                style: ForgeButtonStyle.secondary,
                onPressed: onPressed,
                label: action,
              ),
            ],
          ),
        ),
      ),
    );
  }
}
