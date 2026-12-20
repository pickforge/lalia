import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:pickforge_brand/pickforge_brand.dart';

import '../bridge.dart';
import '../services.dart';
import 'widgets.dart';

/// Apps where the bubble never shows.
class BlockedAppsScreen extends StatelessWidget {
  const BlockedAppsScreen({super.key});

  void _openPicker(BuildContext context) {
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => const _AppPicker()));
  }

  @override
  Widget build(BuildContext context) {
    final system = ServicesScope.of(context).system;
    return Scaffold(
      body: SafeArea(
        child: ListenableBuilder(
          listenable: system,
          builder: (context, _) {
            final blocked = system.bubble.blocked;
            return CustomScrollView(
              slivers: [
                const SliverToBoxAdapter(child: _ScreenHeader(title: 'Hidden in apps')),
                if (blocked.isEmpty)
                  SliverFillRemaining(
                    hasScrollBody: false,
                    child: EmptyState(
                      'The bubble appears in every app.',
                      padding: const EdgeInsets.all(ForgeSpacing.xl),
                      action: ForgeButton(
                        scale: ForgeControlScale.original,
                        onPressed: () => _openPicker(context),
                        label: 'Add apps',
                      ),
                    ),
                  )
                else ...[
                  SliverPadding(
                    padding: const EdgeInsets.fromLTRB(
                      ForgeSpacing.lg,
                      ForgeSpacing.xs,
                      ForgeSpacing.lg,
                      ForgeSpacing.md,
                    ),
                    sliver: SliverToBoxAdapter(
                      child: Align(
                        alignment: Alignment.centerLeft,
                        child: ForgeButton(
                          scale: ForgeControlScale.original,
                          onPressed: () => _openPicker(context),
                          label: 'Add apps',
                        ),
                      ),
                    ),
                  ),
                  SliverPadding(
                    padding: const EdgeInsets.fromLTRB(
                      ForgeSpacing.lg,
                      0,
                      ForgeSpacing.lg,
                      ForgeSpacing.xl,
                    ),
                    sliver: SliverToBoxAdapter(
                      child: SurfaceCard(
                        child: Padding(
                          padding: const EdgeInsets.symmetric(vertical: ForgeSpacing.xs),
                          child: Column(
                            children: [
                              for (var i = 0; i < blocked.length; i++) ...[
                                if (i > 0) const SizedBox(height: ForgeSpacing.xs),
                                _BlockedRow(blocked[i]),
                              ],
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                ],
              ],
            );
          },
        ),
      ),
    );
  }
}

class _ScreenHeader extends StatelessWidget {
  const _ScreenHeader({required this.title});

  final String title;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(
        ForgeSpacing.sm,
        ForgeSpacing.sm,
        ForgeSpacing.inset,
        ForgeSpacing.sm,
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          Tooltip(
            message: 'Back',
            excludeFromSemantics: true,
            child: ForgeButton(
              style: ForgeButtonStyle.circle,
              label: 'Back',
              icon: const Icon(Icons.arrow_back_rounded),
              onPressed: () => Navigator.of(context).maybePop(),
            ),
          ),
          const SizedBox(width: ForgeSpacing.sm),
          Expanded(child: Text(title, style: Theme.of(context).textTheme.titleLarge)),
        ],
      ),
    );
  }
}

class _BlockedRow extends StatelessWidget {
  const _BlockedRow(this.package);

  final String package;

  @override
  Widget build(BuildContext context) {
    final system = ServicesScope.of(context).system;
    final name = system.app(package)?.name ?? package;
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: ForgeSpacing.inset,
        vertical: ForgeSpacing.sm,
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          ExcludeSemantics(child: AppIcon(package, size: 32)),
          const SizedBox(width: ForgeSpacing.md),
          Expanded(
            child: OverflowBar(
              alignment: MainAxisAlignment.spaceBetween,
              overflowAlignment: OverflowBarAlignment.start,
              spacing: ForgeSpacing.sm,
              overflowSpacing: ForgeSpacing.sm,
              children: [
                Padding(
                  padding: const EdgeInsets.symmetric(vertical: ForgeSpacing.xs),
                  child: Text(name, style: Theme.of(context).textTheme.titleMedium),
                ),
                ForgeButton(
                  scale: ForgeControlScale.original,
                  style: ForgeButtonStyle.secondary,
                  onPressed: () => system.unblock(package),
                  label: 'Show',
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _AppPicker extends StatefulWidget {
  const _AppPicker();

  @override
  State<_AppPicker> createState() => _AppPickerState();
}

class _AppPickerState extends State<_AppPicker> {
  final _query = TextEditingController();
  final _searchFocus = FocusNode();
  final _scope = FocusScopeNode();
  final _scroll = ScrollController();
  late Future<List<AppInfo>> _apps;
  bool _loaded = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!_loaded) {
      _loaded = true;
      _apps = ServicesScope.of(context).system.bridge.launchableApps();
    }
  }

  @override
  void dispose() {
    _scroll.dispose();
    _query.dispose();
    _searchFocus.dispose();
    _scope.dispose();
    super.dispose();
  }

  void _reload() {
    setState(() {
      _apps = ServicesScope.of(context).system.bridge.launchableApps();
    });
  }

  void _clearSearch() {
    _query.clear();
    if (_scroll.hasClients) _scroll.jumpTo(0);
    setState(() {});
    _searchFocus.requestFocus();
  }

  void _handleEscape() {
    if (_query.text.isNotEmpty) {
      _clearSearch();
    } else if (_searchFocus.hasFocus) {
      _searchFocus.unfocus();
      _scope.requestFocus();
    } else {
      Navigator.of(context).maybePop();
    }
  }

  @override
  Widget build(BuildContext context) {
    final system = ServicesScope.of(context).system;
    final compact =
        MediaQuery.sizeOf(context).height - MediaQuery.viewInsetsOf(context).bottom < 440;
    return CallbackShortcuts(
      bindings: {
        const SingleActivator(LogicalKeyboardKey.escape): _handleEscape,
        const SingleActivator(LogicalKeyboardKey.keyK, control: true): _searchFocus.requestFocus,
        const SingleActivator(LogicalKeyboardKey.keyF, control: true): _searchFocus.requestFocus,
      },
      child: FocusScope(
        node: _scope,
        autofocus: true,
        child: Scaffold(
          body: SafeArea(
            child: Column(
              children: [
                if (!compact) const _ScreenHeader(title: 'Add apps'),
                _searchBar(context, compact),
                Expanded(
                  child: FutureBuilder<List<AppInfo>>(
                    future: _apps,
                    builder: (context, snapshot) => CustomScrollView(
                      controller: _scroll,
                      keyboardDismissBehavior: ScrollViewKeyboardDismissBehavior.onDrag,
                      slivers: _listSlivers(context, system, snapshot),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _searchBar(BuildContext context, bool compact) => Padding(
    padding: EdgeInsets.fromLTRB(
      compact ? ForgeSpacing.sm : ForgeSpacing.lg,
      ForgeSpacing.xs,
      ForgeSpacing.lg,
      ForgeSpacing.md,
    ),
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        if (compact) ...[
          Tooltip(
            message: 'Back',
            excludeFromSemantics: true,
            child: ForgeButton(
              style: ForgeButtonStyle.circle,
              label: 'Back',
              icon: const Icon(Icons.arrow_back_rounded),
              onPressed: () => Navigator.of(context).maybePop(),
            ),
          ),
          const SizedBox(width: ForgeSpacing.sm),
        ],
        Expanded(
          child: ForgeField(
            scale: ForgeControlScale.original,
            controller: _query,
            focusNode: _searchFocus,
            label: 'Search apps',
            textInputAction: TextInputAction.search,
            onChanged: (_) {
              if (_scroll.hasClients) _scroll.jumpTo(0);
              setState(() {});
            },
          ),
        ),
        if (_query.text.isNotEmpty) ...[
          const SizedBox(width: ForgeSpacing.sm),
          Tooltip(
            message: 'Clear search',
            excludeFromSemantics: true,
            child: ForgeButton(
              style: ForgeButtonStyle.circle,
              label: 'Clear search',
              icon: const Icon(Icons.close_rounded),
              onPressed: _clearSearch,
            ),
          ),
        ],
      ],
    ),
  );

  List<Widget> _listSlivers(
    BuildContext context,
    SystemState system,
    AsyncSnapshot<List<AppInfo>> snapshot,
  ) {
    if (snapshot.connectionState == ConnectionState.waiting) {
      return const [
        SliverFillRemaining(
          hasScrollBody: false,
          child: Center(child: CircularProgressIndicator()),
        ),
      ];
    }
    if (snapshot.hasError) {
      return [
        SliverFillRemaining(
          hasScrollBody: false,
          child: EmptyState(
            'Could not load apps.',
            action: ForgeButton(
              scale: ForgeControlScale.original,
              label: 'Retry',
              onPressed: _reload,
            ),
          ),
        ),
      ];
    }
    final apps = snapshot.data;
    if (apps == null) {
      return const [
        SliverFillRemaining(
          hasScrollBody: false,
          child: Center(child: CircularProgressIndicator()),
        ),
      ];
    }
    if (apps.isEmpty) {
      return const [SliverFillRemaining(hasScrollBody: false, child: EmptyState('No apps found.'))];
    }
    final query = _query.text.trim().toLowerCase();
    final shown = apps.where((app) => app.name.toLowerCase().contains(query)).toList();
    if (shown.isEmpty) {
      return [
        SliverFillRemaining(
          hasScrollBody: false,
          child: EmptyState(
            'No matches.',
            action: ForgeButton(
              scale: ForgeControlScale.original,
              style: ForgeButtonStyle.secondary,
              label: 'Clear search',
              onPressed: _clearSearch,
            ),
          ),
        ),
      ];
    }
    return [
      SliverPadding(
        padding: const EdgeInsets.fromLTRB(ForgeSpacing.lg, 0, ForgeSpacing.lg, ForgeSpacing.xl),
        sliver: ListenableBuilder(
          listenable: system,
          builder: (context, _) => SliverList.separated(
            itemCount: shown.length,
            separatorBuilder: (_, _) => const SizedBox(height: ForgeSpacing.xs),
            itemBuilder: (context, index) {
              final app = shown[index];
              final blocked = system.bubble.blocked.contains(app.package);
              return ForgeSwitchRow(
                scale: ForgeControlScale.original,
                leading: AppIcon(app.package, size: 32),
                label: app.name,
                value: blocked,
                onChanged: (block) =>
                    block ? system.block(app.package) : system.unblock(app.package),
              );
            },
          ),
        ),
      ),
    ];
  }
}
