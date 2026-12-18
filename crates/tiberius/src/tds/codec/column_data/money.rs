use crate::{
    error::Error,
    sql_read_bytes::SqlReadBytes,
    tds::numeric::Numeric,
    ColumnData,
};

// CHAIN-FORK: money and smallmoney are fixed-point with four decimals. They
// are returned as an exact `Numeric` of scale 4 instead of an `f64`.
pub(crate) async fn decode<R>(src: &mut R, len: u8) -> crate::Result<ColumnData<'static>>
where
    R: SqlReadBytes + Unpin,
{
    let res = match len {
        0 => ColumnData::Numeric(None),
        4 => ColumnData::Numeric(Some(Numeric::new_with_scale(
            src.read_i32_le().await? as i128,
            4,
        ))),
        8 => {
            let high = src.read_i32_le().await? as i64;
            let low = src.read_u32_le().await? as i64;
            ColumnData::Numeric(Some(Numeric::new_with_scale(
                ((high << 32) | low) as i128,
                4,
            )))
        }
        _ => {
            return Err(Error::Protocol(
                format!("money: length of {} is invalid", len).into(),
            ))
        }
    };

    Ok(res)
}
