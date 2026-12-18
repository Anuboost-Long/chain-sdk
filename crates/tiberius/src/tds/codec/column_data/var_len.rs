use crate::{sql_read_bytes::SqlReadBytes, tds::codec::VarLenContext, ColumnData, VarLenType};

pub(crate) async fn decode<R>(
    src: &mut R,
    ctx: &VarLenContext,
) -> crate::Result<ColumnData<'static>>
where
    R: SqlReadBytes + Unpin,
{
    use VarLenType::*;

    let ty = ctx.r#type();
    let len = ctx.len();
    let collation = ctx.collation();

    let res = match ty {
        Bitn => super::bit::decode(src).await?,
        Intn => super::int::decode(src, len).await?,
        Floatn => super::float::decode(src, len).await?,
        Guid => super::guid::decode(src).await?,
        BigChar | BigVarChar | NChar | NVarchar => {
            ColumnData::String(super::string::decode(src, ty, len, collation).await?)
        }
        Money => {
            let len = src.read_u8().await?;
            super::money::decode(src, len).await?
        }
        Datetimen => {
            let rlen = src.read_u8().await?;
            super::datetimen::decode(src, rlen, len as u8).await?
        }
        #[cfg(feature = "tds73")]
        Daten => super::date::decode(src).await?,
        #[cfg(feature = "tds73")]
        Timen => super::time::decode(src, len).await?,
        #[cfg(feature = "tds73")]
        Datetime2 => super::datetime2::decode(src, len).await?,
        #[cfg(feature = "tds73")]
        DatetimeOffsetn => super::datetimeoffsetn::decode(src, len).await?,
        BigBinary | BigVarBin => super::binary::decode(src, len).await?,
        Text => super::text::decode(src, collation).await?,
        NText => super::text::decode(src, None).await?,
        Image => super::image::decode(src).await?,
        // CHAIN-FORK: CLR values are always sent as partially length-prefixed
        // chunks, whatever maximum length the column declares.
        Udt => ColumnData::Binary(
            super::plp::decode(src, 0xffff)
                .await?
                .map(std::borrow::Cow::from),
        ),
        // CHAIN-FORK: sql_variant is a 4-byte length and that many bytes; the
        // bytes are skipped, not interpreted.
        SSVariant => {
            let size = src.read_u32_le().await? as usize;
            if size == 0 {
                ColumnData::Binary(None)
            } else {
                for _ in 0..size {
                    src.read_u8().await?;
                }
                ColumnData::Binary(Some(std::borrow::Cow::Owned(Vec::new())))
            }
        }
        #[allow(unreachable_patterns)]
        t => {
            return Err(crate::Error::Protocol(
                format!("unsupported value type: {:?}", t).into(),
            ))
        }
    };

    Ok(res)
}
