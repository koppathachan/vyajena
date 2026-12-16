// app-ui: In-app message cue. Which chats are on screen now, so a message in
// one of them gives no cue. A chat screen registers while it is mounted.
class OpenChats {
  OpenChats._();

  static final List<int> _open = [];

  static void add(int chatId) => _open.add(chatId);

  static void remove(int chatId) => _open.remove(chatId);

  static bool isOpen(int chatId) => _open.contains(chatId);
}
