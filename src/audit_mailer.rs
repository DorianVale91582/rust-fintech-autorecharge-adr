use crate::infrai_client::{EmailSendRequest, InfraiClient, InfraiError};

#[derive(Debug, Clone)]
pub struct RechargeAuditNotice {
    pub finance_to: String,
    pub service_name: String,
    pub previous_balance_usd: f64,
    pub recharge_amount_usd: f64,
    pub trigger_balance_usd: f64,
    pub idempotency_key: String,
}

pub async fn send_recharge_notice(
    infrai: &InfraiClient,
    notice: &RechargeAuditNotice,
) -> Result<String, InfraiError> {
    let subject = format!(
        "[{}] prepaid balance recharge executed",
        notice.service_name
    );
    let body = format!(
        "service: {}\nprevious_balance_usd: {:.2}\ntrigger_balance_usd: {:.2}\nrecharge_amount_usd: {:.2}\nidempotency_key: {}\n",
        notice.service_name,
        notice.previous_balance_usd,
        notice.trigger_balance_usd,
        notice.recharge_amount_usd,
        notice.idempotency_key
    );

    let sent = infrai
        .email_send(&EmailSendRequest {
            to: notice.finance_to.clone(),
            subject,
            body,
        })
        .await?;

    Ok(sent.message_id)
}
