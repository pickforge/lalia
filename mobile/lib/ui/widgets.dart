import 'package:flutter/material.dart';
import 'package:pickforge_brand/pickforge_brand.dart';

import '../services.dart';
import 'calliope_bust.dart';
import 'theme.dart';

/// The big left-aligned title at the top of each tab.
class PageHeader extends StatelessWidget {
  const PageHeader(this.title, {super.key, this.actions = const []});

  final String title;
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(18, 12, 8, 8),
      child: Row(
        children: [
          Expanded(child: Text(title, style: Theme.of(context).textTheme.headlineMedium)),
          ...actions,
        ],
      ),
    );
  }
}

/// A titled group of rows on one card, using spacing instead of dividers.
class Section extends StatelessWidget {
  const Section({super.key, this.title, required this.children, this.padding});

  final String? title;
  final List<Widget> children;
  final EdgeInsetsGeometry? padding;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: padding ?? const EdgeInsets.fromLTRB(18, 0, 18, 20),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (title != null)
            Padding(
              padding: const EdgeInsets.fromLTRB(4, 0, 4, 8),
              child: Text(title!.toUpperCase(), style: Theme.of(context).textTheme.labelSmall),
            ),
          SurfaceCard(
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 4),
              child: Column(
                children: [
                  for (var i = 0; i < children.length; i++) ...[
                    if (i > 0) const SizedBox(height: 2),
                    children[i],
                  ],
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class SurfaceCard extends StatelessWidget {
  const SurfaceCard({super.key, required this.child, this.color = Palette.surface});

  final Widget child;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: color,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(ForgeRadii.card)),
      child: child,
    );
  }
}

/// A settings row with an optional value on the right and a chevron when it opens a page.
class SettingRow extends StatelessWidget {
  const SettingRow({
    super.key,
    required this.title,
    this.icon,
    this.value,
    this.trailing,
    this.onTap,
  });

  final String title;
  final IconData? icon;
  final String? value;
  final Widget? trailing;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    if (trailing != null) {
      return ListTile(
        minTileHeight: 56,
        leading: icon == null ? null : Icon(icon, size: 22),
        title: OverflowBar(
          alignment: MainAxisAlignment.spaceBetween,
          overflowAlignment: OverflowBarAlignment.start,
          spacing: ForgeSpacing.sm,
          children: [Text(title), trailing!],
        ),
        onTap: onTap,
      );
    }
    return ListTile(
      minTileHeight: 56,
      leading: icon == null ? null : Icon(icon, size: 22),
      title: Text(title),
      onTap: onTap,
      trailing: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (value != null)
            ConstrainedBox(
              // Large text leaves the title more room, so it never breaks inside a word.
              constraints: BoxConstraints(
                maxWidth:
                    MediaQuery.sizeOf(context).width *
                    (MediaQuery.textScalerOf(context).scale(1) > 1.5 ? 0.26 : 0.42),
              ),
              child: Text(
                value!,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(color: Palette.muted, fontSize: 14),
              ),
            ),
          if (onTap != null) ...[
            const SizedBox(width: 4),
            const Icon(Icons.chevron_right_rounded, color: Palette.muted),
          ],
        ],
      ),
    );
  }
}

/// A short centered message with Calliope sleeping, for empty lists.
class EmptyState extends StatelessWidget {
  const EmptyState(this.message, {super.key, this.action});

  final String message;
  final Widget? action;

  @override
  Widget build(BuildContext context) {
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(40),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const CalliopeBust(
              state: CalliopeState.sleeping,
              width: 110,
              height: 132,
              animate: false,
            ),
            const SizedBox(height: 12),
            const Text(
              'sleeping',
              style: TextStyle(fontFamily: mono, fontSize: 11, color: Palette.muted),
            ),
            const SizedBox(height: 10),
            Text(
              message,
              textAlign: TextAlign.center,
              style: const TextStyle(color: Palette.muted, fontSize: 15, height: 1.45),
            ),
            if (action != null) ...[const SizedBox(height: 20), action!],
          ],
        ),
      ),
    );
  }
}

/// Static Calliope portrait, shared with the Android launcher.
class BrandMark extends StatelessWidget {
  const BrandMark({super.key, this.size = 48, this.faded = false});

  final double size;
  final bool faded;

  @override
  Widget build(BuildContext context) => Image.asset(
    'assets/branding/calliope.png',
    width: size,
    height: size,
    excludeFromSemantics: true,
    opacity: faded ? const AlwaysStoppedAnimation(0.55) : null,
  );
}

/// Match the portrait scale and vertical offset in BubbleView.kt.
class BubbleGlyph extends StatelessWidget {
  const BubbleGlyph({super.key, required this.size, this.opacity = 1});

  final double size;
  final double opacity;

  @override
  Widget build(BuildContext context) => Opacity(
    opacity: opacity,
    child: SizedBox.square(
      dimension: size,
      child: Center(
        child: Container(
          width: size * 0.8,
          height: size * 0.8,
          alignment: Alignment.center,
          decoration: BoxDecoration(
            color: Palette.surface,
            shape: BoxShape.circle,
            border: Border.all(color: Palette.border, width: size * 0.022),
          ),
          child: Transform.translate(
            offset: Offset(0, size * 0.4 * 0.055),
            child: ForgeFennec(
              character: ForgeFennecCharacter.caliope,
              compact: true,
              animate: false,
              size: Size.square(size * 0.8 * 0.79),
            ),
          ),
        ),
      ),
    ),
  );
}

/// Another app's icon, or a neutral placeholder while it loads or when the app is gone.
class AppIcon extends StatelessWidget {
  const AppIcon(this.package, {super.key, this.size = 20});

  final String package;
  final double size;

  @override
  Widget build(BuildContext context) {
    final system = ServicesScope.of(context).system;
    return ListenableBuilder(
      listenable: system,
      builder: (context, _) {
        final icon = system.app(package)?.icon;
        if (icon != null) {
          return Image.memory(icon, width: size, height: size, gaplessPlayback: true);
        }
        return Container(
          width: size,
          height: size,
          decoration: BoxDecoration(
            color: Palette.raised,
            borderRadius: BorderRadius.circular(size / 4),
          ),
        );
      },
    );
  }
}

/// A rating from 1 to 5 as a row of short bars.
class Meter extends StatelessWidget {
  const Meter({super.key, required this.label, required this.value});

  final String label;
  final int value;

  @override
  Widget build(BuildContext context) {
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(label, style: const TextStyle(fontSize: 12, color: Palette.muted)),
        const SizedBox(width: 6),
        for (var i = 1; i <= 5; i++)
          Container(
            width: 10,
            height: 4,
            margin: const EdgeInsets.only(right: 2),
            decoration: BoxDecoration(
              color: i <= value ? Palette.marble : Palette.raised,
              borderRadius: BorderRadius.circular(2),
            ),
          ),
      ],
    );
  }
}

/// A small rounded pill label, such as "Not inserted" on a history item.
class Tag extends StatelessWidget {
  const Tag(this.text, {super.key, this.color = Palette.ember});

  final String text;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.14),
        borderRadius: BorderRadius.circular(ForgeRadii.pill),
      ),
      child: Text(
        text,
        style: TextStyle(fontFamily: mono, fontSize: 11, fontWeight: FontWeight.w500, color: color),
      ),
    );
  }
}
