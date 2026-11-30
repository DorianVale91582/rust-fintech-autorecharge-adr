use rust_fintech_autorecharge_adr::balance_guard::{handle_payment_event, PaymentEvent, RiskAction};
use rust_fintech_autorecharge_adr::infrai_client::InfraiClient;
use std::env;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let infrai = InfraiClient::from_env()?;

    let event = PaymentEvent {
        service_name: "card-settlement".to_string(),
        charge_usd: 18.0,
        current_balance_usd: 25.0,
        trigger_balance_usd: 20.0,
        recharge_amount_usd: 100.0,
        finance_email: env::var("FINANCE_EMAIL")
            .map_err(|_| "FINANCE_EMAIL is required for the demo recipient")?,
    };

    let outcome = handle_payment_event(&infrai, event).await?;

    println!("decision: {:?}", outcome.decision.action);
    println!("reason: {}", outcome.decision.reason);
    println!("balance_snapshot_usd: {:.2}", outcome.balance_snapshot_usd);

    if outcome.decision.action == RiskAction::RechargeNow {
        if let Some(message_id) = outcome.notification_message_id {
            println!("notification_message_id: {}", message_id);
        }
    }

    Ok(())
}
