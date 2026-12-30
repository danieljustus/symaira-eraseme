import SwiftUI
import SymairaTheme

/// A provider that accepts a password or app password over SMTP. Host and port
/// come from the provider's own help pages.
struct MailProvider: Identifiable, Equatable {
    /// The product name, not translated.
    let id: String
    let host: String
    let port: Int
    /// What has to be done at the provider first.
    var note: String?

    private static var appPasswordNote: String {
        L("This provider needs an app password, not the account password.")
    }
    private static var webmailNote: String { L("First turn on POP3/IMAP access in the webmail settings.") }

    static var all: [MailProvider] { [
        MailProvider(id: "iCloud", host: "smtp.mail.me.com", port: 587, note: appPasswordNote),
        MailProvider(id: "Gmail", host: "smtp.gmail.com", port: 587, note: appPasswordNote),
        MailProvider(id: "GMX", host: "mail.gmx.net", port: 587, note: webmailNote),
        MailProvider(id: "WEB.DE", host: "smtp.web.de", port: 587, note: webmailNote),
        MailProvider(
            id: "Telekom", host: "securesmtp.t-online.de", port: 465,
            note: L("Telekom needs the separate password for email programs.")),
        MailProvider(id: "Posteo", host: "posteo.de", port: 587, note: appPasswordNote),
        MailProvider(id: "mailbox.org", host: "smtp.mailbox.org", port: 587),
        MailProvider(id: "Yahoo", host: "smtp.mail.yahoo.com", port: 465, note: appPasswordNote),
        MailProvider(id: "Fastmail", host: "smtp.fastmail.com", port: 465, note: appPasswordNote),
    ] }

    static func matching(host: String, port: String) -> MailProvider? {
        all.first { $0.host == host && String($0.port) == port }
    }
}

/// Enters or changes the account that sends the requests.
struct MailAccountSheet: View {
    @ObservedObject var mail: MailAccountStore
    @Environment(\.dismiss) private var dismiss
    @State private var host = ""
    @State private var port = "587"
    @State private var username = ""
    @State private var sender = ""
    @State private var password = ""
    @State private var error: String?
    @State private var isSaving = false

    var body: some View {
        NavigationStack {
            Form {
                if let error {
                    Section {
                        SymairaNotice(message: error, tone: .critical)
                    }
                }
                if mail.account?.comesFromEnvironment == true {
                    Section {
                        SymairaNotice(message: Self.environmentNote)
                    }
                }
                Section {
                    Picker(L("Provider"), selection: provider) {
                        Text(L("Other Provider")).tag("")
                        ForEach(MailProvider.all) { Text(verbatim: $0.id).tag($0.id) }
                    }
                    TextField(L("Server"), text: $host, prompt: Text(verbatim: "smtp.example.com"))
                    TextField(L("Port"), text: $port)
                } footer: {
                    if let note = MailProvider.matching(host: host, port: port)?.note {
                        Text(note)
                    }
                }
                Section {
                    TextField(L("User Name"), text: $username, prompt: Text(L("name@example.com")))
                        .textContentType(.username)
                    TextField(L("Sender Address"), text: $sender, prompt: Text(L("Same as the user name")))
                        .textContentType(.emailAddress)
                    SecureField(
                        L("Password"), text: $password,
                        prompt: mail.account?.comesFromEnvironment == false ? Text(L("Leave empty to keep it")) : nil)
                } footer: {
                    Text(L("The password is stored in the keychain of this Mac."))
                }
            }
            .formStyle(.grouped)
            .symairaControlTier(.workbench)
            .navigationTitle(L("Mail Account"))
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L("Cancel")) { dismiss() }
                        .symairaButtonStyle(.secondary)
                        .symairaToolbarItem()
                        .accessibilityIdentifier("symaira.sheet.dismiss")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(L("Save"), action: save)
                        .symairaButtonStyle(.primary)
                        .symairaToolbarItem()
                        .disabled(!canSave)
                        .accessibilityIdentifier("symaira.sheet.primary")
                }
            }
        }
        .frame(width: 520, height: 520)
        .task {
            guard let account = mail.account else { return }
            host = account.host ?? ""
            port = account.port.map(String.init) ?? "587"
            username = account.username ?? ""
            sender = account.from == account.username ? "" : account.from ?? ""
        }
    }

    static var environmentNote: String {
        L("The SYMERASEME_SMTP environment variables are set and take precedence over a stored account.")
    }

    /// Follows the two fields, so a typed server shows as another provider.
    private var provider: Binding<String> {
        Binding(
            get: { MailProvider.matching(host: trimmed(host), port: trimmed(port))?.id ?? "" },
            set: { id in
                let chosen = MailProvider.all.first { $0.id == id }
                host = chosen?.host ?? ""
                port = String(chosen?.port ?? 587)
            })
    }

    private var canSave: Bool {
        !isSaving && !trimmed(host).isEmpty && !trimmed(username).isEmpty
            && Int(trimmed(port)).map(ServerManager.isValidPort) == true
            && (mail.account != nil || !password.isEmpty)
    }

    private func trimmed(_ text: String) -> String {
        text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func save() {
        isSaving = true
        Task {
            error = await mail.save(
                host: trimmed(host), port: trimmed(port), username: trimmed(username),
                from: trimmed(sender), password: password)
            isSaving = false
            if error == nil {
                password = ""
                dismiss()
            }
        }
    }
}

/// The account in Settings: what is stored, a test mail and the removal.
struct MailAccountSection: View {
    @ObservedObject var mail: MailAccountStore
    @State private var editing = false
    @State private var confirmRemoval = false
    @State private var isSending = false
    @State private var outcome: MailAccountStore.TestOutcome?
    @State private var removalError: String?

    var body: some View {
        Section {
            switch mail.state {
            case .unknown:
                ProgressView(L("Loading mail account…"))
                    .controlSize(.small)
            case .missing:
                Text(L("Not set up yet"))
            case .ready(let account):
                details(account)
            case .unreadable(let reason):
                SymairaNotice(title: L("The mail account cannot be read"), message: reason, tone: .critical)
                Button(L("Retry")) { Task { await mail.load() } }
                    .symairaButtonStyle(.secondary)
            }
            if let outcome {
                SymairaNotice(
                    title: outcome.detail == nil ? nil : outcome.message,
                    message: outcome.detail ?? outcome.message,
                    tone: outcome.sent ? .positive : .critical
                ) { self.outcome = nil }
            }
            if let removalError {
                SymairaNotice(message: removalError, tone: .critical) { self.removalError = nil }
            }
            actions
        } header: {
            Text(L("Mail Account"))
        } footer: {
            Text(L("Requests go out from this account. A password entered here is stored in the keychain of this Mac."))
        }
    }

    @ViewBuilder
    private func details(_ account: MailAccount) -> some View {
        if account.comesFromEnvironment {
            SymairaNotice(message: MailAccountSheet.environmentNote)
        }
        LabeledContent(L("Server"), value: account.host ?? "")
        LabeledContent(L("Port"), value: account.port?.plainDigits ?? "")
        LabeledContent(L("Encryption"), value: Self.encryption(account.encryption))
        LabeledContent(L("User Name"), value: account.username ?? "")
        LabeledContent(L("Sender Address"), value: account.from ?? "")
        LabeledContent(L("Password"), value: Self.passwordPlace(account.password))
    }

    private var actions: some View {
        let account = mail.account
        let fromEnvironment = account?.comesFromEnvironment == true
        var unreadable = false
        if case .unreadable = mail.state { unreadable = true }
        return HStack(spacing: SymairaSpacing.medium) {
            if !fromEnvironment {
                Button(account == nil ? L("Set Up Mail Account…") : L("Edit Mail Account…")) { editing = true }
                    .symairaButtonStyle(.secondary)
            }
            if account != nil {
                Button(L("Send Test Mail to Myself"), action: sendTest)
                    .symairaButtonStyle(.secondary)
                    .disabled(isSending)
            }
            if isSending {
                ProgressView()
                    .controlSize(.mini)
                    .accessibilityLabel(L("Sending test mail…"))
            }
            Spacer(minLength: SymairaSpacing.medium)
            // A broken file can only be removed or replaced.
            if (account != nil && !fromEnvironment) || unreadable {
                Button(L("Remove…"), role: .destructive) { confirmRemoval = true }
                    .symairaButtonStyle(.secondary)
                    .disabled(isSending)
            }
        }
        .sheet(isPresented: $editing) { MailAccountSheet(mail: mail) }
        .confirmationDialog(L("Remove Mail Account?"), isPresented: $confirmRemoval, titleVisibility: .visible) {
            Button(L("Remove"), role: .destructive) {
                Task {
                    outcome = nil
                    removalError = await mail.remove()
                }
            }
            Button(L("Cancel"), role: .cancel) {}
        } message: {
            Text(L("The settings and the stored password are deleted. No request can be sent until an account is set up again."))
        }
        .task { await mail.load() }
    }

    private func sendTest() {
        isSending = true
        outcome = nil
        Task {
            outcome = await mail.sendTest()
            isSending = false
        }
    }

    private static func encryption(_ value: String?) -> String {
        switch value {
        case "tls": return "TLS"
        case "starttls": return "STARTTLS"
        default: return L("None")
        }
    }

    private static func passwordPlace(_ value: String?) -> String {
        switch value {
        case "keychain": return L("Stored in the keychain")
        case "reference": return L("Read from a secret reference")
        case "environment": return L("Read from an environment variable")
        default: return L("None")
        }
    }
}
