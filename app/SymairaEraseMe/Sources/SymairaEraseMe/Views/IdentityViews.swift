import SwiftUI
import SymairaTheme

/// Asks for the two details a request needs.
struct IdentitySheet: View {
    @ObservedObject var identity: IdentityStore
    @Environment(\.dismiss) private var dismiss
    @State private var fullName = ""
    @State private var email = ""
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
                Section {
                    TextField(L("Full Name"), text: $fullName)
                        .textContentType(.name)
                    TextField(L("Email Address"), text: $email, prompt: Text(L("name@example.com")))
                        .textContentType(.emailAddress)
                } footer: {
                    Text(L("Brokers need both to find your data. They are stored encrypted on this Mac."))
                }
            }
            .formStyle(.grouped)
            .symairaControlTier(.workbench)
            .navigationTitle(L("Your Details"))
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
                        .disabled(isSaving || trimmed(fullName).isEmpty || trimmed(email).isEmpty)
                        .accessibilityIdentifier("symaira.sheet.primary")
                }
            }
        }
        .frame(width: 520, height: 320)
        .task {
            guard case .ready(let details) = identity.state else { return }
            fullName = details.fullName
            email = details.email
        }
    }

    private func trimmed(_ text: String) -> String {
        text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func save() {
        isSaving = true
        Task {
            error = await identity.save(fullName: trimmed(fullName), email: trimmed(email))
            isSaving = false
            if error == nil { dismiss() }
        }
    }
}

/// The details in Settings, with one button to enter or change them.
struct IdentitySection: View {
    @ObservedObject var identity: IdentityStore
    @State private var editing = false

    var body: some View {
        Section {
            switch identity.state {
            case .unknown:
                ProgressView().controlSize(.small)
            case .missing:
                Text(L("Not entered yet"))
            case .ready(let details):
                LabeledContent(L("Full Name"), value: details.fullName)
                LabeledContent(L("Email Address"), value: details.email)
            case .unreadable(let reason):
                UnreadableDetails(identity: identity, reason: reason)
            }
            Button(identity.hasDetails ? L("Edit Details…") : L("Enter Details…")) { editing = true }
                .symairaButtonStyle(.secondary)
                .sheet(isPresented: $editing) { IdentitySheet(identity: identity) }
                .task { await identity.load() }
        } header: {
            Text(L("Your Details"))
        } footer: {
            Text(L("Brokers need both to find your data. They are stored encrypted on this Mac."))
        }
    }
}

private struct UnreadableDetails: View {
    let identity: IdentityStore
    let reason: String

    var body: some View {
        SymairaNotice(
            title: L("Your saved details cannot be read"),
            message: [IdentityStore.advice(for: reason), reason].compactMap { $0 }.joined(separator: "\n"),
            tone: .critical)
        Button(L("Retry")) { Task { await identity.load() } }
            .symairaButtonStyle(.secondary)
    }
}

/// What a new user does before the first request goes out, instead of an empty
/// dashboard. The next open step carries the primary button.
struct SetupSteps: View {
    @ObservedObject var identity: IdentityStore
    @ObservedObject var mail: MailAccountStore
    @State private var editing: Editing?

    private enum Editing: String, Identifiable {
        case details, mailAccount
        var id: String { rawValue }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.large) {
            VStack(alignment: .leading, spacing: SymairaSpacing.xSmall) {
                Text(L("Have Your Data Deleted"))
                    .symairaText(.heading)
                Text(L("EraseMe asks data brokers to delete what they store about you, and keeps track of their answers and deadlines."))
                    .symairaText(.secondary)
            }
            step(
                1, title: L("Enter your details"), detail: L("Brokers need your name and email address to find your data."),
                isDone: identity.hasDetails, isNext: !identity.hasDetails,
                button: identity.hasDetails ? L("Edit Details…") : L("Enter Details…")
            ) { editing = .details }
            if case .unreadable(let reason) = identity.state {
                UnreadableDetails(identity: identity, reason: reason)
            }
            step(
                2, title: L("Set up your mail account"), detail: L("Requests go out by email from your own address."),
                isDone: mail.account != nil, isNext: identity.hasDetails && mail.account == nil,
                button: mail.account != nil ? L("Edit Mail Account…") : L("Set Up Mail Account…")
            ) { editing = .mailAccount }
            if case .unreadable(let reason) = mail.state {
                SymairaNotice(title: L("The mail account cannot be read"), message: reason, tone: .critical)
            }
            step(
                3, title: L("Create your first campaign"), detail: L("Choose which brokers get a request. Nothing is sent until you execute it."),
                isDone: false, isNext: identity.hasDetails && mail.account != nil, button: L("New Campaign")
            ) { AppCommandCenter.shared.newCampaign() }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .symairaCard()
        .symairaControlTier(.page)
        .sheet(item: $editing) { sheet in
            switch sheet {
            case .details: IdentitySheet(identity: identity)
            case .mailAccount: MailAccountSheet(mail: mail)
            }
        }
        .task {
            await identity.load()
            await mail.load()
        }
    }

    private func step(
        _ number: Int, title: String, detail: String, isDone: Bool, isNext: Bool, button: String, action: @escaping () -> Void
    ) -> some View {
        HStack(spacing: SymairaSpacing.medium) {
            Group {
                if isDone {
                    SymairaIconView(.success, size: 20)
                        .foregroundStyle(BrandColors.confirmed)
                        .accessibilityLabel(L("Done"))
                } else {
                    Text(number.plainDigits)
                        .symairaText(.bodyEmphasized)
                }
            }
            .frame(width: 24)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).symairaText(.bodyEmphasized)
                Text(detail).symairaText(.caption)
            }
            Spacer(minLength: SymairaSpacing.medium)
            Button(button, action: action)
                .symairaButtonStyle(isNext ? .primary : .secondary)
        }
    }
}
