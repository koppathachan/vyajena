// The share extension (app-ui: Vyajena is a share target): lists Vyajena in the
// iPhone's share sheet for a link, text or one picture. It puts the raw item in
// the App Group and opens the app, which picks the chat, encrypts and sends
// through the core. It holds no key and has no keychain group.
import ImageIO
import UIKit
import UniformTypeIdentifiers

/// Opens the app; the Runner's `CFBundleURLTypes` registers the scheme.
private let hostURL = URL(string: "vyajena-share://shared")!

/// The formats the core reads. Others, such as an iPhone's HEIC photos, become
/// JPEG.
private let coreFormats: [UTType] = [.jpeg, .png, .gif, .webP]

/// The longest side of a converted picture; the core makes it smaller still.
private let maxPictureSide = 4096

final class ShareViewController: UIViewController {
  private let message = UILabel()
  private let done = UIButton(type: .system)

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    message.font = .preferredFont(forTextStyle: .headline)
    message.adjustsFontForContentSizeCategory = true
    message.textAlignment = .center
    message.numberOfLines = 0
    done.setTitle("OK", for: .normal)
    done.titleLabel?.font = .preferredFont(forTextStyle: .headline)
    done.addAction(UIAction { [weak self] _ in self?.finish() }, for: .touchUpInside)
    let stack = UIStackView(arrangedSubviews: [message, done])
    stack.axis = .vertical
    stack.spacing = 20
    stack.isHidden = true
    stack.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(stack)
    NSLayoutConstraint.activate([
      stack.centerYAnchor.constraint(equalTo: view.centerYAnchor),
      stack.leadingAnchor.constraint(equalTo: view.layoutMarginsGuide.leadingAnchor),
      stack.trailingAnchor.constraint(equalTo: view.layoutMarginsGuide.trailingAnchor),
    ])
    Task { await handOver() }
  }

  private func handOver() async {
    do {
      guard try await save() else { return say("Vyajena can't take this") }
    } catch {
      SharedFolder.remove()
      return say("Couldn't share to Vyajena")
    }
    if await openApp() {
      finish()
    } else {
      say("Open Vyajena to finish")
    }
  }

  /// Leaves the shared item for the app; false if there is nothing it can take.
  private func save() async throws -> Bool {
    let items = (extensionContext?.inputItems ?? []).compactMap { $0 as? NSExtensionItem }
    let attachments = items.flatMap { $0.attachments ?? [] }
    var link: String?
    var text: String?
    for attachment in attachments {
      if link == nil { link = await webLink(attachment) }
      if text == nil { text = await plainText(attachment) }
    }
    if text == nil && link != nil {
      text = items.lazy.compactMap { $0.attributedContentText?.string }.first { !$0.isEmpty }
    }
    if let whole = titled(link, text) {
      let folder = try SharedFolder.emptied()
      try writeManifest(["type": "text", "text": whole], in: folder)
      return true
    }
    for attachment in attachments
    where attachment.hasItemConformingToTypeIdentifier(UTType.image.identifier) {
      let folder = try SharedFolder.emptied()
      try await savePicture(attachment, to: SharedFolder.picture(in: folder))
      try writeManifest(["type": "image"], in: folder)
      return true
    }
    return false
  }

  /// The text and then its link, as Android gets them from the same apps.
  private func titled(_ link: String?, _ text: String?) -> String? {
    let text = text?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
    guard let link else { return text.isEmpty ? nil : text }
    if text.isEmpty { return link }
    return text.contains(link) ? text : "\(text)\n\(link)"
  }

  private func webLink(_ attachment: NSItemProvider) async -> String? {
    guard attachment.hasItemConformingToTypeIdentifier(UTType.url.identifier),
      !attachment.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier),
      let url = try? await attachment.loadItem(forTypeIdentifier: UTType.url.identifier) as? URL,
      ["https", "http"].contains(url.scheme?.lowercased() ?? "")
    else { return nil }
    return url.absoluteString
  }

  private func plainText(_ attachment: NSItemProvider) async -> String? {
    guard attachment.hasItemConformingToTypeIdentifier(UTType.plainText.identifier) else {
      return nil
    }
    switch try? await attachment.loadItem(forTypeIdentifier: UTType.plainText.identifier) {
    case let text as String: return text
    case let data as Data: return String(data: data, encoding: .utf8)
    default: return nil
    }
  }

  private func savePicture(_ attachment: NSItemProvider, to target: URL) async throws {
    let given = attachment.registeredTypeIdentifiers.compactMap { UTType($0) }
    let format =
      given.first { type in coreFormats.contains { type.conforms(to: $0) } }
      ?? given.first { $0.conforms(to: .image) } ?? .image
    let direct = coreFormats.contains { format.conforms(to: $0) }
    try await withCheckedThrowingContinuation { (result: CheckedContinuation<Void, Error>) in
      attachment.loadFileRepresentation(forTypeIdentifier: format.identifier) { file, error in
        result.resume(
          with: Result {
            guard let file else { throw error ?? CocoaError(.fileReadUnknown) }
            if direct {
              try FileManager.default.copyItem(at: file, to: target)
            } else {
              try Self.writeJPEG(of: file, to: target)
            }
            try FileManager.default.setAttributes(
              [.protectionKey: FileProtectionType.complete], ofItemAtPath: target.path)
          })
      }
    }
  }

  /// Decodes at the size it writes, as an extension has little memory.
  private static func writeJPEG(of file: URL, to target: URL) throws {
    let options: [CFString: Any] = [
      kCGImageSourceCreateThumbnailFromImageAlways: true,
      kCGImageSourceCreateThumbnailWithTransform: true,
      kCGImageSourceThumbnailMaxPixelSize: maxPictureSide,
    ]
    guard let source = CGImageSourceCreateWithURL(file as CFURL, nil),
      let picture = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary),
      let output = CGImageDestinationCreateWithURL(
        target as CFURL, UTType.jpeg.identifier as CFString, 1, nil)
    else { throw CocoaError(.fileReadCorruptFile) }
    CGImageDestinationAddImage(
      output, picture, [kCGImageDestinationLossyCompressionQuality: 0.92] as CFDictionary)
    guard CGImageDestinationFinalize(output) else { throw CocoaError(.fileWriteUnknown) }
  }

  private func writeManifest(_ item: [String: Any], in folder: URL) throws {
    var item = item
    item["at"] = Date().timeIntervalSince1970
    try JSONSerialization.data(withJSONObject: item)
      .write(to: SharedFolder.manifest(in: folder), options: [.atomic, .completeFileProtection])
  }

  /// Asks the share sheet's app, then this sheet's scene, then the application
  /// object: iOS promises none of them for a share extension, and the app takes
  /// the item on its next opening if all refuse.
  private func openApp() async -> Bool {
    if let context = extensionContext, await context.open(hostURL) { return true }
    if let scene = view.window?.windowScene, await scene.open(hostURL, options: nil) {
      return true
    }
    var responder: UIResponder? = self
    while let current = responder {
      if let application = current as? UIApplication {
        return await application.open(hostURL, options: [:])
      }
      responder = current.next
    }
    return false
  }

  private func say(_ text: String) {
    message.text = text
    message.superview?.isHidden = false
    UIAccessibility.post(notification: .screenChanged, argument: message)
  }

  private func finish() {
    extensionContext?.completeRequest(returningItems: nil)
  }
}
