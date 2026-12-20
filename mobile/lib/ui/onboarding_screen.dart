import 'package:flutter/material.dart';
import 'package:pickforge_brand/pickforge_brand.dart';

import '../models.dart';
import '../services.dart';
import 'calliope_bust.dart';
import 'models_screen.dart';
import 'theme.dart';
import 'widgets.dart';

/// The three things dictation needs: the microphone, the bubble service, and a model. It is
/// the first screen until the user finishes or skips it, and History links back to it.
class OnboardingScreen extends StatelessWidget {
  const OnboardingScreen({super.key, this.first = false});

  /// True when it is the app's first screen rather than a page over History.
  final bool first;

  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    return Scaffold(
      body: SafeArea(
        child: ListenableBuilder(
          listenable: Listenable.merge([services.system, services.models, services.settings]),
          builder: (context, _) {
            final status = services.system.status;
            final current = modelById(services.settings.settings.model);
            final hasModel = current != null && services.models.isDownloaded(current);
            final ready = status.microphone && status.service && hasModel;
            final bustState = ready ? CalliopeState.idle : CalliopeState.needsYou;
            return ListView(
              padding: EdgeInsets.fromLTRB(
                ForgeSpacing.inset,
                first ? ForgeSpacing.xl : ForgeSpacing.sm,
                ForgeSpacing.inset,
                ForgeSpacing.xl,
              ),
              children: [
                if (!first) ...[_backButton(context), const SizedBox(height: ForgeSpacing.sm)],
                _header(context, bustState),
                const SizedBox(height: ForgeSpacing.xl),
                _Step(
                  number: 1,
                  title: 'Allow the microphone',
                  done: status.microphone,
                  action: 'Allow',
                  onPressed: services.system.bridge.requestMicrophone,
                ),
                _Step(
                  number: 2,
                  title: 'Turn on the bubble',
                  detail: 'In Accessibility, open Installed apps, then Lalia dictation.',
                  done: status.service,
                  action: 'Open',
                  onPressed: services.system.bridge.openAccessibilitySettings,
                ),
                _Step(
                  number: 3,
                  title: 'Download a model',
                  detail: hasModel ? current.name : '${recommendedModel.size}. Use Wi-Fi.',
                  done: hasModel,
                  footer: ModelDownload(model: recommendedModel),
                ),
                const SizedBox(height: ForgeSpacing.md),
                ForgeButton(
                  scale: ForgeControlScale.original,
                  label: 'Done',
                  onPressed: ready ? () => _finish(context, services) : null,
                ),
                if (first && !ready) ...[
                  const SizedBox(height: ForgeSpacing.sm),
                  ForgeButton(
                    scale: ForgeControlScale.original,
                    style: ForgeButtonStyle.secondary,
                    onPressed: () => _finish(context, services),
                    label: 'Skip for now',
                  ),
                ],
              ],
            );
          },
        ),
      ),
    );
  }

  Widget _backButton(BuildContext context) => Align(
    alignment: Alignment.centerLeft,
    child: Tooltip(
      message: 'Back',
      excludeFromSemantics: true,
      child: ForgeButton(
        style: ForgeButtonStyle.circle,
        label: 'Back',
        icon: const Icon(Icons.arrow_back_rounded),
        onPressed: () => Navigator.of(context).maybePop(),
      ),
    ),
  );

  Widget _header(BuildContext context, CalliopeState bustState) {
    final stack = MediaQuery.textScalerOf(context).scale(1) >= 1.75;
    final title = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text('Set up Lalia', style: Theme.of(context).textTheme.headlineMedium),
        const SizedBox(height: ForgeSpacing.xs),
        Text(
          bustState.label,
          style: ForgeTheme.code.copyWith(fontSize: 11, color: bustState.labelColor),
        ),
      ],
    );
    final bust = CalliopeBust(state: bustState, width: 100, height: 120);
    if (stack) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          bust,
          const SizedBox(height: ForgeSpacing.md),
          title,
        ],
      );
    }
    return Row(
      crossAxisAlignment: CrossAxisAlignment.end,
      children: [
        bust,
        const SizedBox(width: ForgeSpacing.lg),
        Expanded(
          child: Padding(
            padding: const EdgeInsets.only(bottom: ForgeSpacing.sm),
            child: title,
          ),
        ),
      ],
    );
  }

  void _finish(BuildContext context, Services services) {
    if (first) {
      services.finishOnboarding();
    } else {
      Navigator.of(context).pop();
    }
  }
}

class _Step extends StatelessWidget {
  const _Step({
    required this.number,
    required this.title,
    required this.done,
    this.action,
    this.onPressed,
    this.detail,
    this.footer,
  });

  final int number;
  final String title;
  final String? detail;
  final bool done;
  final String? action;
  final VoidCallback? onPressed;
  final Widget? footer;

  @override
  Widget build(BuildContext context) {
    final duration = forgeDuration(context, ForgeMotion.state);
    return Padding(
      padding: const EdgeInsets.only(bottom: ForgeSpacing.md),
      child: SurfaceCard(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: EdgeInsets.fromLTRB(
                ForgeSpacing.lg,
                ForgeSpacing.lg,
                ForgeSpacing.lg,
                footer != null && !done ? ForgeSpacing.xs : ForgeSpacing.lg,
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [_headerRow(duration), _actionSection(duration)],
              ),
            ),
            AnimatedSize(
              duration: duration,
              curve: ForgeMotion.easeForge,
              alignment: Alignment.topCenter,
              child: footer != null && !done
                  ? Padding(
                      padding: const EdgeInsets.only(bottom: ForgeSpacing.sm),
                      child: footer,
                    )
                  : const SizedBox.shrink(),
            ),
          ],
        ),
      ),
    );
  }

  Widget _headerRow(Duration duration) => Row(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      _badge(duration),
      const SizedBox(width: ForgeSpacing.md),
      Expanded(
        child: _StepTitle(title: title, detail: detail, done: done),
      ),
    ],
  );

  Widget _badge(Duration duration) => AnimatedContainer(
    duration: duration,
    curve: ForgeMotion.easeForge,
    constraints: const BoxConstraints(minWidth: 32, minHeight: 32),
    padding: const EdgeInsets.symmetric(horizontal: ForgeSpacing.sm, vertical: ForgeSpacing.xs),
    alignment: Alignment.center,
    decoration: BoxDecoration(
      borderRadius: BorderRadius.circular(ForgeRadii.pill),
      color: done ? Palette.ember : Palette.raised,
    ),
    child: done
        ? const Icon(Icons.check_rounded, size: 20, color: Palette.canvas)
        : Text('$number', style: ForgeTheme.code.copyWith(fontSize: 14, color: Palette.text)),
  );

  Widget _actionSection(Duration duration) => AnimatedSize(
    duration: duration,
    curve: ForgeMotion.easeForge,
    alignment: Alignment.topCenter,
    child: !done && action != null
        ? Padding(
            padding: const EdgeInsets.only(top: ForgeSpacing.md),
            child: Align(
              alignment: Alignment.centerLeft,
              child: ForgeButton(
                scale: ForgeControlScale.original,
                label: action!,
                onPressed: onPressed,
              ),
            ),
          )
        : const SizedBox.shrink(),
  );
}

class _StepTitle extends StatelessWidget {
  const _StepTitle({required this.title, required this.detail, required this.done});

  final String title;
  final String? detail;
  final bool done;

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          title,
          style: text.titleMedium?.copyWith(
            fontSize: 16,
            fontWeight: FontWeight.w600,
            color: done ? Palette.muted : Palette.text,
          ),
        ),
        if (detail != null) ...[
          const SizedBox(height: ForgeSpacing.xs),
          Text(
            detail!,
            style: text.bodyMedium?.copyWith(fontSize: 13, color: Palette.muted, height: 1.35),
          ),
        ],
      ],
    );
  }
}
