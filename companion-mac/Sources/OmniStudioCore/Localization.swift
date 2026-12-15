import Foundation

public enum AppLanguage: String, CaseIterable, Sendable {
    case en
    case fr

    public var displayName: String {
        switch self {
        case .en: return "English"
        case .fr: return "Francais"
        }
    }
}

public final class Localizer: ObservableObject, @unchecked Sendable {
    @Published public var language: AppLanguage {
        didSet {
            UserDefaults.standard.set(language.rawValue, forKey: "omni_studio_lang")
            loadStrings()
        }
    }

    private var table: [String: String] = [:]

    public init(language: AppLanguage? = nil) {
        if let explicit = language {
            self.language = explicit
        } else if let saved = UserDefaults.standard.string(forKey: "omni_studio_lang"),
                  let parsed = AppLanguage(rawValue: saved) {
            self.language = parsed
        } else {
            let sys = Locale.current.language.languageCode?.identifier ?? "en"
            self.language = (sys == "fr") ? .fr : .en
        }
        loadStrings()
    }

    public func t(_ key: String) -> String {
        table[key] ?? key
    }

    public static func locateLocalesDir() -> URL? {
        if let res = Bundle.main.resourceURL?.appendingPathComponent("locales"),
           FileManager.default.fileExists(atPath: res.appendingPathComponent("en.json").path) {
            return res
        }
        var cur = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
        for _ in 0..<5 {
            let candidate = cur.appendingPathComponent("locales")
            if FileManager.default.fileExists(atPath: candidate.appendingPathComponent("en.json").path) {
                return candidate
            }
            cur.deleteLastPathComponent()
        }
        return nil
    }

    public static func loadDictionary(lang: AppLanguage, in dir: URL? = nil) -> [String: String] {
        guard let folder = dir ?? locateLocalesDir() else { return [:] }
        let file = folder.appendingPathComponent("\(lang.rawValue).json")
        guard let data = try? Data(contentsOf: file),
              let dict = try? JSONDecoder().decode([String: String].self, from: data) else {
            return [:]
        }
        return dict
    }

    private func loadStrings() {
        table = Self.loadDictionary(lang: language)
    }
}
