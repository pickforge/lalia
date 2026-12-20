import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../services.dart';
import 'dictionary_screen.dart';
import 'history_screen.dart';
import 'settings_screen.dart';

class HomeShell extends StatefulWidget {
  const HomeShell({super.key});

  @override
  State<HomeShell> createState() => _HomeShellState();
}

class _HomeShellState extends State<HomeShell> {
  int _tab = 0;
  final _search = FocusNode();
  final _scope = FocusScopeNode();

  @override
  void dispose() {
    _search.dispose();
    _scope.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return CallbackShortcuts(
      bindings: {
        if (_tab == 0) ...{
          if (ServicesScope.of(context).updater case final updater?)
            const SingleActivator(LogicalKeyboardKey.escape): updater.cancel,
          const SingleActivator(LogicalKeyboardKey.keyK, control: true): _search.requestFocus,
          const SingleActivator(LogicalKeyboardKey.keyF, control: true): _search.requestFocus,
        },
      },
      child: FocusScope(
        node: _scope,
        autofocus: true,
        child: Scaffold(
          body: SafeArea(
            bottom: false,
            child: IndexedStack(
              index: _tab,
              children: [
                HistoryScreen(search: _search),
                const DictionaryScreen(),
                const SettingsScreen(),
              ],
            ),
          ),
          bottomNavigationBar: NavigationBar(
            selectedIndex: _tab,
            onDestinationSelected: (tab) {
              if (_tab != tab) _scope.focusedChild?.unfocus();
              setState(() => _tab = tab);
            },
            destinations: const [
              NavigationDestination(icon: Icon(Icons.notes_rounded), label: 'History'),
              NavigationDestination(
                icon: Icon(Icons.menu_book_outlined),
                selectedIcon: Icon(Icons.menu_book_rounded),
                label: 'Dictionary',
              ),
              NavigationDestination(icon: Icon(Icons.tune_rounded), label: 'Settings'),
            ],
          ),
        ),
      ),
    );
  }
}
