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
      appBar: first ? null : AppBar(),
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
              padding: const EdgeInsets.fromLTRB(18, 20, 18, 24),
              children: [
                _header(context, bustState),
                const SizedBox(height: 24),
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
                const SizedBox(height: 20),
                ForgeButton(
                  scale: ForgeControlScale.original,
                  label: 'Done',
                  onPressed: ready ? () => _finish(context, services) : null,
                ),
                if (first && !ready) ...[
                  const SizedBox(height: 8),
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

  Widget _header(BuildContext context, CalliopeState bustState) => Row(
    crossAxisAlignment: CrossAxisAlignment.end,
    children: [
      CalliopeBust(state: bustState, width: 100, height: 120),
      const SizedBox(width: 16),
      Expanded(
        child: Padding(
          padding: const EdgeInsets.only(bottom: 10),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text('Set up Lalia', style: Theme.of(context).textTheme.headlineMedium),
              const SizedBox(height: 6),
              Text(
                bustState.label,
                style: TextStyle(fontFamily: mono, fontSize: 11, color: bustState.labelColor),
              ),
            ],
          ),
        ),
      ),
    ],
  );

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
    return Padding(
      padding: const EdgeInsets.only(bottom: 12),
      child: SurfaceCard(
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 16, 16, 16),
          child: Column(
            children: [
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  AnimatedContainer(
                    duration: forgeDuration(context, ForgeMotion.state),
                    width: 32,
                    height: 32,
                    alignment: Alignment.center,
                    decoration: BoxDecoration(
                      shape: BoxShape.circle,
                      color: done ? Palette.ember : Palette.raised,
                    ),
                    child: done
                        ? const Icon(Icons.check_rounded, size: 20, color: Palette.canvas)
                        : Text('$number', style: const TextStyle(fontFamily: mono, fontSize: 14)),
                  ),
                  const SizedBox(width: 14),
                  Expanded(
                    child: _StepTitle(title: title, detail: detail, done: done),
                  ),
                ],
              ),
              if (footer != null && !done)
                Padding(
                  padding: const EdgeInsets.only(top: ForgeSpacing.sm),
                  child: footer,
                ),
              if (!done && action != null)
                Padding(
                  padding: const EdgeInsets.only(left: 46, top: 14),
                  child: Align(
                    alignment: Alignment.centerLeft,
                    child: ForgeButton(
                      scale: ForgeControlScale.original,
                      label: action!,
                      onPressed: onPressed,
                    ),
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

class _StepTitle extends StatelessWidget {
  const _StepTitle({required this.title, required this.detail, required this.done});

  final String title;
  final String? detail;
  final bool done;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          title,
          style: TextStyle(
            fontSize: 16,
            fontWeight: FontWeight.w600,
            color: done ? Palette.muted : Palette.text,
          ),
        ),
        if (detail != null) ...[
          const SizedBox(height: 3),
          Text(detail!, style: const TextStyle(fontSize: 13, color: Palette.muted, height: 1.35)),
        ],
      ],
    );
  }
}
