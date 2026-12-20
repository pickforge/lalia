import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:pickforge_brand/pickforge_brand.dart';

import '../models.dart';
import '../services.dart';
import 'calliope_bust.dart';
import 'format.dart';
import 'widgets.dart';

class ModelsScreen extends StatelessWidget {
  const ModelsScreen({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Model')),
      body: ListView(
        padding: const EdgeInsets.fromLTRB(16, 8, 16, 24),
        children: [for (final model in models) _ModelCard(model: model)],
      ),
    );
  }
}

/// Downloads [model] and makes it the dictation model when none works yet.
Future<void> downloadAndUse(Services services, SpeechModel model) async {
  if (!await services.models.download(model)) return;
  final current = modelById(services.settings.settings.model);
  if (current == null || !services.models.isDownloaded(current)) {
    await services.settings.update(services.settings.settings.copyWith(model: model.id));
  }
}

Future<bool> _confirmModel(BuildContext context, SpeechModel model, {bool delete = false}) async {
  final action = delete ? 'Delete' : 'Download';
  final result = await ForgePanel.show<bool>(
    context,
    builder: (panel) => Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        const CalliopeBust(state: CalliopeState.needsYou, width: 80, height: 96),
        Text('$action ${model.name}?', style: Theme.of(panel).textTheme.titleLarge),
        const SizedBox(height: ForgeSpacing.sm),
        Text(
          delete
              ? 'This frees ${model.size}. You can download it again later.'
              : '${model.size}. Use Wi-Fi to avoid mobile data charges.',
        ),
        const SizedBox(height: ForgeSpacing.lg),
        Wrap(
          spacing: ForgeSpacing.sm,
          runSpacing: ForgeSpacing.sm,
          children: [
            ForgeButton(
              scale: ForgeControlScale.original,
              label: 'Cancel',
              autofocus: true,
              style: ForgeButtonStyle.secondary,
              onPressed: () => Navigator.pop(panel, false),
            ),
            ForgeButton(
              scale: ForgeControlScale.original,
              label: action,
              onPressed: () => Navigator.pop(panel, true),
            ),
          ],
        ),
      ],
    ),
  );
  return result == true;
}

class _ModelCard extends StatelessWidget {
  const _ModelCard({required this.model});

  final SpeechModel model;

  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    return ListenableBuilder(
      listenable: Listenable.merge([services.models, services.settings]),
      builder: (context, _) {
        final downloaded = services.models.isDownloaded(model);
        final selected = downloaded && services.settings.settings.model == model.id;
        return Padding(
          padding: const EdgeInsets.only(bottom: ForgeSpacing.sm),
          child: SurfaceCard(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (!downloaded)
                  ModelDownload(model: model)
                else
                  Container(
                    color: selected ? ForgeTheme.of(context).selection : null,
                    constraints: const BoxConstraints(minHeight: ForgeSpacing.listRowMinHeight),
                    padding: const EdgeInsets.symmetric(
                      horizontal: ForgeSpacing.md,
                      vertical: ForgeSpacing.sm,
                    ),
                    child: Row(
                      children: [
                        Semantics(
                          container: true,
                          liveRegion: true,
                          selected: selected,
                          label: '${model.name} downloaded',
                          child: const ExcludeSemantics(child: ForgeProgressRing(value: 1)),
                        ),
                        const SizedBox(width: ForgeSpacing.sm),
                        Expanded(
                          child: Column(
                            mainAxisSize: MainAxisSize.min,
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(model.name, style: Theme.of(context).textTheme.titleMedium),
                              if (selected) const Text('Selected', style: ForgeTheme.stateLabel),
                            ],
                          ),
                        ),
                        if (!selected)
                          ForgeButton(
                            scale: ForgeControlScale.original,
                            label: 'Use',
                            onPressed: () => services.settings.update(
                              services.settings.settings.copyWith(model: model.id),
                            ),
                          ),
                        IconButton(
                          tooltip: 'Delete',
                          icon: const Icon(Icons.delete_outline_rounded),
                          onPressed: () => _confirmDelete(context, services),
                        ),
                      ],
                    ),
                  ),
                Padding(
                  padding: const EdgeInsets.fromLTRB(
                    ForgeSpacing.md,
                    0,
                    ForgeSpacing.md,
                    ForgeSpacing.md,
                  ),
                  child: Wrap(
                    crossAxisAlignment: WrapCrossAlignment.center,
                    spacing: ForgeSpacing.md,
                    runSpacing: ForgeSpacing.sm,
                    children: [
                      Text(model.size, style: ForgeTheme.stateLabel),
                      Meter(label: 'Speed', value: model.speed),
                      Meter(label: 'Accuracy', value: model.accuracy),
                      if (model == recommendedModel) const Tag('Recommended'),
                    ],
                  ),
                ),
              ],
            ),
          ),
        );
      },
    );
  }

  Future<void> _confirmDelete(BuildContext context, Services services) async {
    if (!await _confirmModel(context, model, delete: true)) return;
    // A dictation in progress may still load these files.
    await services.pipeline.settled();
    await services.models.delete(model);
    // Frees the model if it was loaded.
    services.pipeline.warm();
  }
}

/// The same download control stays mounted through setup, progress and retry.
class ModelDownload extends StatefulWidget {
  const ModelDownload({super.key, required this.model});

  final SpeechModel model;

  @override
  State<ModelDownload> createState() => _ModelDownloadState();
}

class _ModelDownloadState extends State<ModelDownload> {
  final action = FocusNode();

  @override
  void dispose() {
    action.dispose();
    super.dispose();
  }

  Future<void> start(Services services) async {
    final model = widget.model;
    action.requestFocus();
    if (services.models.errorOf(model) == null && !models.any(services.models.isDownloaded)) {
      final confirmed = await _confirmModel(context, model);
      if (!mounted) return;
      action.requestFocus();
      if (!confirmed) return;
    }
    await downloadAndUse(services, model);
  }

  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    final model = widget.model;
    final progress = services.models.progressOf(model);
    final error = services.models.errorOf(model);
    void cancel() => services.models.cancel(model);
    final (label, icon) = switch ((progress, error)) {
      (double _, _) => ('Cancel', Icons.close_rounded),
      (_, String _) => ('Retry', Icons.refresh_rounded),
      _ => ('Download', Icons.download_rounded),
    };
    return CallbackShortcuts(
      bindings: {if (progress != null) const SingleActivator(LogicalKeyboardKey.escape): cancel},
      child: Container(
        constraints: const BoxConstraints(minHeight: ForgeSpacing.listRowMinHeight),
        padding: const EdgeInsets.symmetric(horizontal: ForgeSpacing.md, vertical: ForgeSpacing.sm),
        child: Row(
          children: [
            ExcludeSemantics(
              child: ForgeProgressRing(
                value: pendingProgress(progress ?? 0),
                child: const ForgeLasca(size: 28, active: false),
              ),
            ),
            const SizedBox(width: ForgeSpacing.sm),
            Expanded(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(model.name, style: Theme.of(context).textTheme.titleMedium),
                  Stack(
                    children: [
                      // Reserve enough space for the largest transfer label at this text scale.
                      Opacity(
                        opacity: 0,
                        child: Text(downloadStatus(1, model.bytes), style: ForgeTheme.stateLabel),
                      ),
                      Semantics(
                        liveRegion: error != null,
                        child: Text(
                          error ??
                              (progress == null ? label : downloadStatus(progress, model.bytes)),
                          style: ForgeTheme.stateLabel.copyWith(
                            color: error == null ? ForgeColors.muted : ForgeColors.ember,
                          ),
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            ),
            const SizedBox(width: ForgeSpacing.sm),
            Tooltip(
              message: label,
              excludeFromSemantics: true,
              child: ForgeButton(
                style: ForgeButtonStyle.circle,
                label: label,
                icon: Icon(icon),
                focusNode: action,
                onPressed: progress != null ? cancel : () => start(services),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
