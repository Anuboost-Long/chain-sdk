// CHAIN-FORK: a whole batch as ordered events, nothing dropped.
//
// `QueryStream` skips info messages, errors, environment changes and the
// per-statement counts. A SQL client needs them, in the order the server sent
// them (a PRINT between two result sets stays between them).
use crate::{
    client::Connection,
    row::{Column, ColumnType},
    tds::{
        codec::{
            BaseMetaDataColumn, FixedLenType, TokenColMetaData, TokenEnvChange, TokenError,
            TokenInfo, TypeInfo, VarLenType,
        },
        stream::{ReceivedToken, TokenStream},
    },
    Error, Row,
};
use futures_util::{
    io::{AsyncRead, AsyncWrite},
    stream::{BoxStream, Stream},
};
use std::{
    collections::VecDeque,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

/// What the server told us about one result column.
#[derive(Debug, Clone)]
pub struct ColumnDescription {
    pub name: String,
    /// Lowercase SQL Server type name: `nvarchar`, `decimal`, `smallmoney`, ...
    /// `hierarchyid`, `geography` and `geometry` are named; any other CLR type
    /// is `udt`.
    pub sql_type: &'static str,
    pub nullable: bool,
    pub precision: Option<u8>,
    pub scale: Option<u8>,
}

#[derive(Debug)]
pub enum BatchEvent {
    ResultSetStarted {
        index: usize,
        columns: Arc<Vec<Column>>,
        descriptions: Vec<ColumnDescription>,
    },
    Row(Row),
    ResultSetEnded {
        index: usize,
        row_count: u64,
    },
    /// PRINT, informational messages and warnings.
    Message(TokenInfo),
    /// A statement error. The batch may continue after it.
    Error(TokenError),
    /// The session's database context changed, e.g. by `USE`.
    DatabaseChanged(String),
    /// A statement that returned no rows reported a count.
    RowsAffected(u64),
    /// Last event. `cancelled` is true once the server acknowledged an attention.
    Finished { cancelled: bool },
}

pub struct BatchStream<'a> {
    tokens: BoxStream<'a, crate::Result<ReceivedToken>>,
    columns: Option<Arc<Vec<Column>>>,
    result_index: Option<usize>,
    rows_in_set: u64,
    cancelled: bool,
    queued: VecDeque<BatchEvent>,
    done: bool,
}

impl<'a> BatchStream<'a> {
    pub(crate) fn new<S>(connection: &'a mut Connection<S>) -> Self
    where
        S: AsyncRead + AsyncWrite + Unpin + Send,
    {
        Self {
            tokens: TokenStream::new(connection).try_unfold(),
            columns: None,
            result_index: None,
            rows_in_set: 0,
            cancelled: false,
            queued: VecDeque::new(),
            done: false,
        }
    }

    fn end_result_set(&mut self) -> bool {
        match (self.columns.take(), self.result_index) {
            (Some(_), Some(index)) => {
                let row_count = std::mem::take(&mut self.rows_in_set);
                self.queued
                    .push_back(BatchEvent::ResultSetEnded { index, row_count });
                true
            }
            _ => false,
        }
    }

    fn handle(&mut self, token: ReceivedToken) {
        match token {
            ReceivedToken::NewResultset(meta) => {
                self.end_result_set();
                let descriptions = describe(&meta);
                let columns = Arc::new(
                    meta.columns
                        .iter()
                        .map(|c| Column {
                            name: c.col_name.to_string(),
                            column_type: ColumnType::from(&c.base.ty),
                        })
                        .collect::<Vec<_>>(),
                );
                let index = self.result_index.map_or(0, |i| i + 1);
                self.result_index = Some(index);
                self.columns = Some(columns.clone());
                self.rows_in_set = 0;
                self.queued.push_back(BatchEvent::ResultSetStarted {
                    index,
                    columns,
                    descriptions,
                });
            }
            ReceivedToken::Row(data) => {
                if let (Some(columns), Some(result_index)) = (&self.columns, self.result_index) {
                    self.rows_in_set += 1;
                    self.queued.push_back(BatchEvent::Row(Row {
                        columns: columns.clone(),
                        data,
                        result_index,
                    }));
                }
            }
            ReceivedToken::Info(info) => self.queued.push_back(BatchEvent::Message(info)),
            ReceivedToken::Error(error) => self.queued.push_back(BatchEvent::Error(error)),
            ReceivedToken::EnvChange(TokenEnvChange::Database(new, _)) => {
                self.queued.push_back(BatchEvent::DatabaseChanged(new))
            }
            ReceivedToken::Done(done) | ReceivedToken::DoneInProc(done) => {
                if done.is_attention() {
                    self.cancelled = true;
                }
                if !self.end_result_set() && done.has_count() {
                    self.queued.push_back(BatchEvent::RowsAffected(done.rows()));
                }
            }
            ReceivedToken::DoneProc(done) => {
                if done.is_attention() {
                    self.cancelled = true;
                }
                self.end_result_set();
            }
            _ => (),
        }
    }
}

impl<'a> Stream for BatchStream<'a> {
    type Item = crate::Result<BatchEvent>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();

        loop {
            if let Some(event) = this.queued.pop_front() {
                return Poll::Ready(Some(Ok(event)));
            }
            if this.done {
                return Poll::Ready(None);
            }

            match Pin::new(&mut this.tokens).poll_next(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Some(Ok(token))) => this.handle(token),
                // The token stream reports the first server error again when it
                // ends; it was already delivered as an event.
                Poll::Ready(Some(Err(Error::Server(_)))) | Poll::Ready(None) => {
                    this.end_result_set();
                    this.queued.push_back(BatchEvent::Finished {
                        cancelled: this.cancelled,
                    });
                    this.done = true;
                }
                Poll::Ready(Some(Err(e))) => {
                    this.done = true;
                    return Poll::Ready(Some(Err(e)));
                }
            }
        }
    }
}

fn describe(meta: &TokenColMetaData<'_>) -> Vec<ColumnDescription> {
    meta.columns
        .iter()
        .map(|c| {
            let (precision, scale) = match &c.base.ty {
                TypeInfo::VarLenSizedPrecision {
                    precision, scale, ..
                } => (Some(*precision), Some(*scale)),
                _ => (None, None),
            };
            ColumnDescription {
                name: c.col_name.to_string(),
                sql_type: sql_type_name(&c.base),
                nullable: c
                    .base
                    .flags
                    .contains(crate::tds::codec::ColumnFlag::Nullable),
                precision,
                scale,
            }
        })
        .collect()
}

fn sql_type_name(base: &BaseMetaDataColumn) -> &'static str {
    match &base.ty {
        TypeInfo::FixedLen(ty) => match ty {
            FixedLenType::Null => "null",
            FixedLenType::Int1 => "tinyint",
            FixedLenType::Bit => "bit",
            FixedLenType::Int2 => "smallint",
            FixedLenType::Int4 => "int",
            FixedLenType::Datetime4 => "smalldatetime",
            FixedLenType::Float4 => "real",
            FixedLenType::Money => "money",
            FixedLenType::Datetime => "datetime",
            FixedLenType::Float8 => "float",
            FixedLenType::Money4 => "smallmoney",
            FixedLenType::Int8 => "bigint",
        },
        TypeInfo::Xml { .. } => "xml",
        TypeInfo::VarLenSized(cx) => cx
            .udt_name()
            .unwrap_or_else(|| var_len_name(cx.r#type(), cx.len())),
        TypeInfo::VarLenSizedPrecision { ty, size, .. } => var_len_name(*ty, *size),
    }
}

fn var_len_name(ty: VarLenType, len: usize) -> &'static str {
    match ty {
        VarLenType::Guid => "uniqueidentifier",
        VarLenType::Intn => match len {
            1 => "tinyint",
            2 => "smallint",
            4 => "int",
            _ => "bigint",
        },
        VarLenType::Bitn => "bit",
        VarLenType::Decimaln => "decimal",
        VarLenType::Numericn => "numeric",
        VarLenType::Floatn => {
            if len == 4 {
                "real"
            } else {
                "float"
            }
        }
        VarLenType::Money => {
            if len == 4 {
                "smallmoney"
            } else {
                "money"
            }
        }
        VarLenType::Datetimen => {
            if len == 4 {
                "smalldatetime"
            } else {
                "datetime"
            }
        }
        #[cfg(feature = "tds73")]
        VarLenType::Daten => "date",
        #[cfg(feature = "tds73")]
        VarLenType::Timen => "time",
        #[cfg(feature = "tds73")]
        VarLenType::Datetime2 => "datetime2",
        #[cfg(feature = "tds73")]
        VarLenType::DatetimeOffsetn => "datetimeoffset",
        VarLenType::BigVarBin => "varbinary",
        VarLenType::BigVarChar => "varchar",
        VarLenType::BigBinary => "binary",
        VarLenType::BigChar => "char",
        VarLenType::NVarchar => "nvarchar",
        VarLenType::NChar => "nchar",
        VarLenType::Xml => "xml",
        VarLenType::Udt => "udt",
        VarLenType::Text => "text",
        VarLenType::Image => "image",
        VarLenType::NText => "ntext",
        VarLenType::SSVariant => "sql_variant",
    }
}
