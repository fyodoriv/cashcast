// A synthetic MoneyWiz-like Core Data model and store, for tests of
// engine/moneywiz-writer. No real data and no MoneyWiz app.
//
//   moneywiz_synthetic build MODEL.mom STORE.sqlite   prints the model checksum
//   moneywiz_synthetic dump MODEL.mom STORE.sqlite    prints every row as JSON

import CoreData
import Foundation

func attribute(_ name: String, _ type: NSAttributeType) -> NSAttributeDescription {
    let a = NSAttributeDescription()
    a.name = name
    a.attributeType = type
    a.isOptional = true
    return a
}

func entity(_ name: String, _ properties: [NSPropertyDescription]) -> NSEntityDescription {
    let e = NSEntityDescription()
    e.name = name
    e.managedObjectClassName = "NSManagedObject"
    e.properties = properties
    return e
}

/// Two to-one sides that are each other's inverse, as MoneyWiz's links are.
func link(_ a: NSEntityDescription, _ aName: String, _ b: NSEntityDescription, _ bName: String) {
    let x = NSRelationshipDescription()
    let y = NSRelationshipDescription()
    (x.name, y.name) = (aName, bName)
    (x.destinationEntity, y.destinationEntity) = (b, a)
    (x.inverseRelationship, y.inverseRelationship) = (y, x)
    for r in [x, y] {
        r.isOptional = true
        r.maxCount = 1
        r.deleteRule = .nullifyDeleteRule
    }
    a.properties.append(x)
    b.properties.append(y)
}

func toOne(_ from: NSEntityDescription, _ name: String, _ to: NSEntityDescription) {
    let r = NSRelationshipDescription()
    r.name = name
    r.destinationEntity = to
    r.isOptional = true
    r.maxCount = 1
    r.deleteRule = .nullifyDeleteRule
    from.properties.append(r)
}

func model() -> NSManagedObjectModel {
    let account = entity("Account", [attribute("GID", .stringAttributeType), attribute("name", .stringAttributeType), attribute("currencyName", .stringAttributeType)])
    let row = entity("Transaction", [
        attribute("GID", .stringAttributeType), attribute("amount", .doubleAttributeType),
        attribute("date", .dateAttributeType), attribute("notes", .stringAttributeType),
    ])
    let deposit = entity("DepositTransaction", [])
    let withdraw = entity("WithdrawTransaction", [])
    let into = entity("TransferDepositTransaction", ["originalAmount", "originalSenderAmount", "currencyExchangeRate", "originalExchangeRate"].map { attribute($0, .doubleAttributeType) })
    let out = entity("TransferWithdrawTransaction", ["originalRecipientAmount", "currencyExchangeRate", "originalExchangeRate"].map { attribute($0, .doubleAttributeType) })
    row.subentities = [deposit, withdraw, into, out]
    toOne(row, "account", account)
    toOne(into, "senderAccount", account)
    toOne(out, "recipientAccount", account)
    link(into, "senderTransaction", out, "recipientTransaction")
    let category = entity("Category", [attribute("GID", .stringAttributeType), attribute("name", .stringAttributeType)])
    toOne(category, "parentCategory", category)
    toOne(category, "user", account)
    let part = entity("CategoryAssigment", [attribute("amount", .doubleAttributeType)])
    toOne(part, "transaction", row)
    toOne(part, "category", category)
    let payee = entity("Payee", [attribute("name", .stringAttributeType)])
    toOne(row, "payee", payee)
    let tag = entity("Tag", [attribute("name", .stringAttributeType)])
    let tags = NSRelationshipDescription()
    let tagged = NSRelationshipDescription()
    (tags.name, tagged.name) = ("tags", "transactions")
    (tags.destinationEntity, tagged.destinationEntity) = (tag, row)
    (tags.inverseRelationship, tagged.inverseRelationship) = (tagged, tags)
    (tags.maxCount, tagged.maxCount) = (0, 0)
    (tags.isOptional, tagged.isOptional) = (true, true)
    row.properties.append(tags)
    tag.properties.append(tagged)
    let investment = entity("InvestmentAccount", [])
    account.subentities = [investment]
    let holding = entity("InvestmentHolding", [attribute("symbol", .stringAttributeType)])
    toOne(row, "investmentHolding", holding)
    let m = NSManagedObjectModel()
    m.entities = [account, investment, row, deposit, withdraw, into, out, category, part, payee, tag, holding]
    return m
}

func open(_ m: NSManagedObjectModel, _ path: String) throws -> NSManagedObjectContext {
    let coordinator = NSPersistentStoreCoordinator(managedObjectModel: m)
    try coordinator.addPersistentStore(
        ofType: NSSQLiteStoreType, configurationName: nil, at: URL(fileURLWithPath: path),
        options: [NSPersistentHistoryTrackingKey: true as NSNumber])
    let ctx = NSManagedObjectContext(concurrencyType: .mainQueueConcurrencyType)
    ctx.persistentStoreCoordinator = coordinator
    return ctx
}

let noon: Date = {
    let f = DateFormatter()
    f.locale = Locale(identifier: "en_US_POSIX")
    f.timeZone = .current
    f.dateFormat = "yyyy-MM-dd HH:mm"
    return f.date(from: "2026-04-08 12:00")!
}()

/// Accounts A (here), B (sent the money) and C (wrongly linked). B -> C is a
/// false transfer of 456.00; A holds the plain deposit of the same money.
/// `mismatch`: the linked deposit in C is 123.00 of other money instead.
func fill(_ ctx: NSManagedObjectContext, mismatch: Bool) throws {
    func new(_ name: String, _ values: [String: Any]) -> NSManagedObject {
        let o = NSEntityDescription.insertNewObject(forEntityName: name, into: ctx)
        values.forEach { o.setValue($0.value, forKey: $0.key) }
        return o
    }
    let a = new("Account", ["GID": "a", "name": "CANARYA", "currencyName": "CAD"])
    let b = new("Account", ["GID": "b", "name": "CANARYB", "currencyName": "CAD"])
    let c = new("Account", ["GID": "c", "name": "CANARYC", "currencyName": "CAD"])
    let payee = new("Payee", ["name": "CANARYPAYEE"])
    let tag = new("Tag", ["name": "CANARYTAG"])
    let here = new("DepositTransaction", ["GID": "here", "amount": 456.0, "date": noon, "notes": "CANARYNOTE", "account": a, "payee": payee])
    here.mutableSetValue(forKey: "tags").add(tag)
    // An investment account, and a row that sits on a holding.
    let v = new("InvestmentAccount", ["GID": "v", "name": "CANARYV", "currencyName": "CAD"])
    let coin = new("InvestmentHolding", ["symbol": "CANARYCOIN"])
    _ = new("DepositTransaction", ["GID": "invest", "amount": 456.0, "date": noon, "account": v])
    _ = new("DepositTransaction", ["GID": "held", "amount": 456.0, "date": noon, "account": a, "investmentHolding": coin])
    let sent = new("TransferWithdrawTransaction", ["GID": "sent", "amount": -456.0, "date": noon, "account": b, "recipientAccount": c])
    let false_ = new("TransferDepositTransaction", ["GID": "false", "amount": mismatch ? 123.0 : 456.0, "date": noon, "account": c, "senderAccount": b, "originalSenderAmount": -456.0])
    false_.setValue(sent, forKey: "senderTransaction")
    if mismatch {
        // As MoneyWiz stores a link between two amounts: a rate joins them.
        let rate = 123.0 / 456.0
        sent.setValuesForKeys(["originalRecipientAmount": 123.0, "currencyExchangeRate": rate, "originalExchangeRate": rate])
        false_.setValuesForKeys(["originalAmount": 456.0, "currencyExchangeRate": rate, "originalExchangeRate": rate])
    }
    _ = new("WithdrawTransaction", ["GID": "other", "amount": -12.0, "date": noon, "account": c])
    try ctx.save()
}

func dump(_ ctx: NSManagedObjectContext) throws -> [[String: Any]] {
    let request = NSFetchRequest<NSManagedObject>(entityName: "Transaction")
    return try ctx.fetch(request).map { t in
        func number(_ key: String) -> Double {
            t.entity.attributesByName[key] == nil ? 0 : (t.value(forKey: key) as? Double) ?? 0
        }
        func related(_ key: String, _ field: String) -> String {
            guard t.entity.relationshipsByName[key] != nil, let o = t.value(forKey: key) as? NSManagedObject else { return "" }
            return (o.value(forKey: field) as? String) ?? ""
        }
        let tags = (t.value(forKey: "tags") as? Set<NSManagedObject>) ?? []
        return [
            "payee": related("payee", "name"),
            "tags": tags.compactMap { $0.value(forKey: "name") as? String }.sorted().joined(separator: ","),
            "holding": related("investmentHolding", "symbol"),
            "gid": (t.value(forKey: "GID") as? String) ?? "",
            "entity": t.entity.name ?? "",
            "amount": (t.value(forKey: "amount") as? Double) ?? 0,
            "sender_amount": number("originalSenderAmount"),
            "recipient_amount": number("originalRecipientAmount"),
            "own_amount": number("originalAmount"),
            "rates": [number("currencyExchangeRate"), number("originalExchangeRate")],
            "notes": (t.value(forKey: "notes") as? String) ?? "",
            "account": related("account", "name"),
            "to": related("recipientAccount", "name"),
            "from": related("senderAccount", "name"),
            "pair": related("senderTransaction", "GID") + related("recipientTransaction", "GID"),
        ]
    }.sorted { ($0["gid"] as! String) < ($1["gid"] as! String) }
}

let args = CommandLine.arguments
guard args.count == 4 else { exit(64) }
if args[1].hasPrefix("build") {
    let m = model()
    try NSKeyedArchiver.archivedData(withRootObject: m, requiringSecureCoding: false).write(to: URL(fileURLWithPath: args[2]))
    let loaded = NSManagedObjectModel(contentsOf: URL(fileURLWithPath: args[2]))!
    try fill(try open(loaded, args[3]), mismatch: args[1] == "build-mismatch")
    print(loaded.versionChecksum)
} else {
    let loaded = NSManagedObjectModel(contentsOf: URL(fileURLWithPath: args[2]))!
    let data = try JSONSerialization.data(withJSONObject: try dump(try open(loaded, args[3])))
    print(String(data: data, encoding: .utf8)!)
}
