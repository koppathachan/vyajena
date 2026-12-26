import Flutter
import Photos
import UIKit

/// app-ui: Save a photo or video (change `save-resend-media`). Adds one picture
/// or clip to the user's photo library, with add-only access: the app can never
/// read the library. Nothing is converted here; the core makes the picture file
/// and the clip is already an MP4.
///
/// The method channel (`chat.vyajena/gallery`):
/// - `ask` -> Bool: asks for add-only access if iOS has not asked yet; whether the
///   app has it.
/// - `saveImage({bytes, png})`, `saveVideo({path})`: ask when needed, then add. A
///   `FlutterError` with code `denied` when the user refused, `failed` otherwise.
/// - `openSettings`: the app's page in Settings.
enum Gallery {
  static let channelName = "chat.vyajena/gallery"

  static func handle(_ call: FlutterMethodCall, _ result: @escaping FlutterResult) {
    let args = call.arguments as? [String: Any]
    switch call.method {
    case "ask":
      ask { allowed in result(allowed) }
    case "saveImage":
      guard let data = (args?["bytes"] as? FlutterStandardTypedData)?.data else {
        result(failed("no picture"))
        return
      }
      add(result) { $0.addResource(with: .photo, data: data, options: nil) }
    case "saveVideo":
      guard let path = args?["path"] as? String else {
        result(failed("no clip"))
        return
      }
      add(result) {
        $0.addResource(with: .video, fileURL: URL(fileURLWithPath: path), options: nil)
      }
    case "openSettings":
      if let url = URL(string: UIApplication.openSettingsURLString) {
        UIApplication.shared.open(url)
      }
      result(nil)
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  private static func ask(_ done: @escaping (Bool) -> Void) {
    PHPhotoLibrary.requestAuthorization(for: .addOnly) { status in
      DispatchQueue.main.async { done(status == .authorized || status == .limited) }
    }
  }

  private static func add(
    _ result: @escaping FlutterResult,
    _ resource: @escaping (PHAssetCreationRequest) -> Void
  ) {
    ask { allowed in
      guard allowed else {
        result(FlutterError(code: "denied", message: nil, details: nil))
        return
      }
      PHPhotoLibrary.shared().performChanges({
        resource(PHAssetCreationRequest.forAsset())
      }) { added, error in
        DispatchQueue.main.async {
          result(added ? nil : failed(error?.localizedDescription))
        }
      }
    }
  }

  private static func failed(_ message: String?) -> FlutterError {
    FlutterError(code: "failed", message: message, details: nil)
  }
}
