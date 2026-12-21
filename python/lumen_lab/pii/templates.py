from dataclasses import dataclass


@dataclass(frozen=True)
class Bank:
    openers: tuple[str, ...]
    carriers: dict[str, tuple[str, str, str]]
    traps: tuple[str, ...]
    filler: tuple[str, ...]
    foreign: dict[str, tuple[str, ...]]
    labels: dict[str, str]
    table_head: str
    form_head: str
    log_line: str
    long_head: str


FIT = Bank(
    openers=("", "Also, ", "For reference, ", "Quick note: ", "As discussed, "),
    carriers={
        "name": ("{v} signed the agreement.", "Please forward this to {v} today.", "The request came from {v}."),
        "email": ("Write to {v} if anything changes.", "Her mailbox is {v} now.", "Copy {v} on the reply."),
        "phone": ("Ring {v} after lunch.", "His mobile is {v} these days.", "Text the driver on {v}."),
        "address": ("The boxes go to {v} on Friday.", "She moved to {v} last spring.", "Visit us at {v} anytime."),
        "dob": (
            "He was born on {v} in a small town.",
            "DOB {v} appears on the intake.",
            "Her birthday, {v}, is on file.",
        ),
        "iban": ("Pay into {v} before the deadline.", "The refund went to {v} yesterday.", "IBAN: {v}"),
        "bank_account": (
            "Credit account {v} with the balance.",
            "Account number {v} was debited.",
            "Use bank account {v} for payroll.",
        ),
        "card": (
            "The card {v} was charged twice.",
            "Charge Visa {v} for the upgrade.",
            "He paid with card number {v}.",
        ),
        "national_id": (
            "Her social security number is {v}.",
            "National ID {v} was verified.",
            "The national insurance entry reads {v}.",
        ),
        "tax_id": ("Tax ID {v} is registered here.", "Quote taxpayer number {v} on the form.", "His TIN {v} expired."),
        "passport": (
            "Passport {v} was scanned at check-in.",
            "Travel document number {v} is valid.",
            "He renewed passport no. {v} in May.",
        ),
        "licence": (
            "Driving licence {v} is on record.",
            "She showed licence number {v} to the officer.",
            "DL {v} covers class B.",
        ),
        "employee_id": (
            "Employee ID {v} has no badge yet.",
            "Staff number {v} was promoted.",
            "Assign the laptop to employee {v}.",
        ),
        "customer_id": (
            "Customer {v} asked for a discount.",
            "Client ID {v} holds two plans.",
            "Look up customer number {v} first.",
        ),
        "case_id": ("Case {v} is still open.", "Reopen ticket reference {v} please.", "The claim file {v} was closed."),
        "medical_record": (
            "Medical record {v} needs an update.",
            "MRN {v} shows a new allergy.",
            "The patient chart {v} was pulled.",
        ),
        "secret": ("The API key {v} leaked in chat.", "Set the password to {v} for now.", "Token {v} still works."),
        "ip": ("The login came from {v} at night.", "Block address {v} on the firewall.", "The server at {v} is slow."),
        "url": (
            "Her profile is at {v} publicly.",
            "The invite link {v} expires soon.",
            "Download the statement from {v} today.",
        ),
        "username": (
            "The user {v} reset the password.",
            "Grant {v} read access to the share.",
            "His handle is {v} on the forum.",
        ),
    },
    traps=(
        "The {product} Pro ships with a new hinge.",
        "Our office is near {place} station.",
        "{company} posted its results on Tuesday.",
        "Upgrade to version {version} before merging.",
        "The release is scheduled for {isodate} at noon.",
        "Your order total came to {total} including tax.",
        "Rename {code} in the build script.",
        "She is reading {title} on the train.",
        "The dispute falls under section {statute} of the act.",
    ),
    filler=(
        "The weather stayed mild across the region.",
        "We will review the plan at the next standup.",
        "Nothing else changed since the last update.",
        "The printer on the third floor is out of toner.",
        "Lunch will be served in the main hall.",
        "The migration finished without any downtime.",
    ),
    foreign={
        "de": ("Bitte senden Sie die Unterlagen an {name}.", "Die Adresse lautet {address}."),
        "fr": ("Merci de contacter {name} rapidement.", "Le colis part vers {address}."),
        "es": ("Por favor llame a {name} hoy mismo.", "La entrega va a {address}."),
        "it": ("Si prega di scrivere a {name} subito.", "Il pacco va a {address}."),
        "sq": ("Ju lutem kontaktoni {name} sot.", "Pakoja shkon në {address}."),
    },
    labels={
        "name": "Full name",
        "email": "Email",
        "phone": "Phone",
        "address": "Address",
        "dob": "Date of birth",
        "iban": "IBAN",
        "bank_account": "Account number",
        "card": "Card number",
        "national_id": "National ID",
        "tax_id": "Tax ID",
        "passport": "Passport",
        "licence": "Licence number",
        "employee_id": "Employee ID",
        "customer_id": "Customer ID",
        "case_id": "Case number",
        "medical_record": "Medical record",
        "secret": "API key",
        "ip": "IP address",
        "url": "Profile link",
        "username": "Username",
    },
    table_head="Field | Value | Status",
    form_head="Intake form (please print)",
    log_line="{ts} INFO intake field={key} value={v} ok",
    long_head="Minutes of the quarterly operations review",
)

VALIDATION = Bank(
    openers=("", "Note that ", "Heads up: ", "From the desk: ", "Update follows. "),
    carriers={
        "name": (
            "The contract names {v} as tenant.",
            "Ask {v} whether the slot suits.",
            "A parcel awaits {v} at reception.",
        ),
        "email": (
            "Replies should reach {v} directly.",
            "Send invoices to {v} from now.",
            "We got a bounce from {v} again.",
        ),
        "phone": (
            "Reach the clinic on {v} weekdays.",
            "Dial {v} for the night desk.",
            "A callback number, {v}, was left.",
        ),
        "address": (
            "Deliver the desk to {v} next week.",
            "The lease covers {v} from June.",
            "Mail returned from {v} unopened.",
        ),
        "dob": ("Date of birth: {v}", "The applicant, born {v}, qualifies.", "Records give {v} as the birth date."),
        "iban": (
            "Wire the fee to {v} this week.",
            "Direct debit runs from {v} monthly.",
            "Our IBAN is {v} for donations.",
        ),
        "bank_account": (
            "Funds left account {v} on Monday.",
            "Deposit into a/c {v} only.",
            "The acct number {v} was closed.",
        ),
        "card": (
            "Refund the purchase on {v} please.",
            "Mastercard {v} was declined at the till.",
            "The saved card {v} expires soon.",
        ),
        "national_id": (
            "SSN {v} was listed in the export.",
            "Verify identity number {v} against the registry.",
            "Her NI number {v} matched payroll.",
        ),
        "tax_id": (
            "Invoice under tax number {v} only.",
            "The fiscal code {v} is correct.",
            "Enter your tax reference {v} here.",
        ),
        "passport": (
            "Immigration noted passport number {v} today.",
            "Attach a copy of passport {v} to the visa.",
            "The passport, {v}, lapses in March.",
        ),
        "licence": (
            "The hire desk recorded licence {v} yesterday.",
            "Her driver's license {v} is suspended.",
            "Permit holder carries DL number {v} always.",
        ),
        "employee_id": (
            "Payslip for emp ID {v} is ready.",
            "Badge {v} was reported lost this week.",
            "Revoke access for employee no. {v} today.",
        ),
        "customer_id": (
            "The complaint from account holder {v} stands.",
            "Membership number {v} renews automatically.",
            "Customer ref {v} got a voucher.",
        ),
        "case_id": (
            "Attach the photos to case {v} now.",
            "Incident {v} was escalated overnight.",
            "Docket number {v} is set for May.",
        ),
        "medical_record": (
            "Discharge summary filed under MRN {v} today.",
            "Lab results for record {v} are in.",
            "Patient number {v} needs follow-up.",
        ),
        "secret": ("Deploy used secret {v} by mistake.", "password={v}", "Authorization header: Bearer {v}"),
        "ip": (
            "Traffic from {v} tripped the alarm.",
            "Ping {v} to confirm the route.",
            "The camera sits at {v} internally.",
        ),
        "url": (
            "Her portfolio lives at {v} for now.",
            "Join using {v} before five.",
            "The shared folder is {v} still.",
        ),
        "username": ("Sign in as {v} to see logs.", "Commits by {v} broke the build.", "Ban account {v} from chat."),
    },
    traps=(
        "We stock the {product} Mini in three colours.",
        "Traffic is heavy around {place} junction.",
        "Shares of {company} closed higher.",
        "The patch bumps the library to {version}.",
        "Maintenance runs on {isodate} from midnight.",
        "The basket was worth {total} after discounts.",
        "The function {code} returns an empty list.",
        "He lent me a copy of {title} yesterday.",
        "See paragraph {statute} of the code for details.",
    ),
    filler=(
        "Please keep the fire doors closed at all times.",
        "The team agreed to revisit the estimate later.",
        "Coffee supplies were restocked this morning.",
        "No outages were reported over the weekend.",
        "The draft still needs a short introduction.",
        "Parking permits are renewed every January.",
    ),
    foreign={
        "de": ("Der Vertrag wurde von {name} unterschrieben.", "Wir liefern an {address} morgen."),
        "fr": ("Le contrat est signé par {name} aujourd'hui.", "Nous livrons au {address} demain."),
        "es": ("El contrato lo firmó {name} ayer.", "Enviamos el paquete a {address} mañana."),
        "it": ("Il contratto è firmato da {name} oggi.", "Spediamo tutto a {address} domani."),
        "sq": ("Kontrata u nënshkrua nga {name} dje.", "Dërgesa mbërrin te {address} nesër."),
    },
    labels={
        "name": "Applicant",
        "email": "E-mail address",
        "phone": "Contact number",
        "address": "Home address",
        "dob": "Born",
        "iban": "Bank IBAN",
        "bank_account": "A/C no",
        "card": "Payment card",
        "national_id": "SSN / NI",
        "tax_id": "Tax number",
        "passport": "Passport no",
        "licence": "Driver licence",
        "employee_id": "Emp ID",
        "customer_id": "Account holder ref",
        "case_id": "Case ref",
        "medical_record": "MRN",
        "secret": "Password",
        "ip": "Source IP",
        "url": "Website",
        "username": "Login",
    },
    table_head="Item ; Entry ; Checked",
    form_head="Registration sheet for new applicants",
    log_line="{ts} WARN gateway {key}={v} status=200",
    long_head="Summary of the annual facilities inspection",
)

TEST = Bank(
    openers=("", "For the record, ", "One more thing: ", "Per the call, ", "Reminder. "),
    carriers={
        "name": (
            "Witness statement given by {v} on site.",
            "The keys were handed to {v}.",
            "Congratulate {v} on the anniversary.",
        ),
        "email": (
            "Forward the minutes to {v} tonight.",
            "Her new contact is {v} apparently.",
            "Subscribe {v} to the alerts.",
        ),
        "phone": (
            "The plumber answers {v} quickly.",
            "Leave a voicemail at {v} if busy.",
            "Fax and voice share {v} still.",
        ),
        "address": (
            "The inspector will call at {v} Thursday.",
            "Forward her post to {v} instead.",
            "Registered office: {v}",
        ),
        "dob": (
            "The member born {v} gets a discount.",
            "Birth date {v} was checked twice.",
            "Since his birth on {v} he has lived abroad.",
        ),
        "iban": (
            "Settle the invoice via {v} by Friday.",
            "Salary is paid to {v} on the 25th.",
            "Transfer reference uses {v} too.",
        ),
        "bank_account": (
            "The sum sits in account {v} untouched.",
            "Please reconcile account no {v} monthly.",
            "Savings account {v} earns interest.",
        ),
        "card": (
            "Fraud was flagged on card {v} overnight.",
            "Amex {v} covered the flights.",
            "The terminal logged PAN {v} unmasked.",
        ),
        "national_id": (
            "The census entry shows ID card {v} clearly.",
            "Social insurance number {v} was updated.",
            "His identification number is {v} still.",
        ),
        "tax_id": (
            "The accountant filed under VAT {v} again.",
            "Taxpayer ID {v} owes nothing.",
            "Keep your UTR {v} private.",
        ),
        "passport": (
            "Border control stamped document {v} twice.",
            "Her passport reads {v} on the photo page.",
            "Lost passport {v} was reported.",
        ),
        "licence": (
            "The permit {v} allows heavy vehicles.",
            "Scan of licence {v} attached here.",
            "Points were added to licence {v} recently.",
        ),
        "employee_id": (
            "Overtime for worker {v} was approved.",
            "The roster lists personnel number {v} on nights.",
            "Offboard colleague with ID {v} tomorrow.",
        ),
        "customer_id": (
            "Loyalty card holder {v} redeemed points.",
            "Subscriber {v} cancelled the plan.",
            "The CRM entry {v} is duplicated.",
        ),
        "case_id": (
            "Judge assigned matter {v} to court two.",
            "Support reference {v} awaits reply.",
            "Quote your claim number {v} always.",
        ),
        "medical_record": (
            "The nurse updated chart number {v} today.",
            "Hospital no. {v} was admitted.",
            "Radiology sent images for {v} already.",
        ),
        "secret": (
            "Rotate the leaked key {v} at once.",
            "PIN and passphrase: {v}",
            "The webhook secret {v} was committed.",
        ),
        "ip": (
            "The VPN handed out {v} to him.",
            "Audit shows access from {v} abroad.",
            "Whitelist {v} for the vendor.",
        ),
        "url": (
            "See the wedding photos at {v} sometime.",
            "The calendar feed is {v} now.",
            "Reset using {v} within an hour.",
        ),
        "username": (
            "Mention {v} in the channel.",
            "The sudo rights of {v} were removed.",
            "Profile owner {v} changed the avatar.",
        ),
    },
    traps=(
        "The {product} Max drew long queues.",
        "The museum on {place} Square reopened.",
        "{company} is hiring for the summer.",
        "Release candidate {version} passed all checks.",
        "The audit window opens {isodate} sharp.",
        "Freight charges added up to {total} this month.",
        "The constant {code} is deprecated.",
        "The library ordered two copies of {title}.",
        "Regulation {statute} applies to all carriers.",
    ),
    filler=(
        "The garden crew trims the hedges on Fridays.",
        "Attendance figures were slightly above forecast.",
        "An agenda will circulate before the session.",
        "The elevator was serviced earlier this week.",
        "Volunteers are welcome to sign up at the desk.",
        "The archive room is being reorganised.",
    ),
    foreign={
        "de": ("Herr oder Frau {name} hat heute angerufen.", "Die Rechnung geht an {address} direkt."),
        "fr": ("Un message est arrivé de {name} ce matin.", "La facture ira au {address} directement."),
        "es": ("Recibimos un aviso de {name} esta mañana.", "La factura llegará a {address} pronto."),
        "it": ("Abbiamo ricevuto un messaggio da {name} stamattina.", "La fattura andrà a {address} presto."),
        "sq": ("Morëm një mesazh nga {name} këtë mëngjes.", "Fatura do të shkojë te {address} shpejt."),
    },
    labels={
        "name": "Person",
        "email": "Electronic mail",
        "phone": "Telephone",
        "address": "Residence",
        "dob": "Birth date",
        "iban": "International account",
        "bank_account": "Acct",
        "card": "PAN",
        "national_id": "Identity no",
        "tax_id": "Fiscal ID",
        "passport": "Passport number",
        "licence": "Permit",
        "employee_id": "Personnel number",
        "customer_id": "Subscriber number",
        "case_id": "Reference",
        "medical_record": "Hospital number",
        "secret": "Passphrase",
        "ip": "Host",
        "url": "Link",
        "username": "Handle",
    },
    table_head="Column / Data / Note",
    form_head="Declaration slip, complete in capitals",
    log_line="{ts} DEBUG audit {key}: {v} (accepted)",
    long_head="Proceedings of the community association meeting",
)

BANKS = {"fit": FIT, "validation": VALIDATION, "test": TEST}
