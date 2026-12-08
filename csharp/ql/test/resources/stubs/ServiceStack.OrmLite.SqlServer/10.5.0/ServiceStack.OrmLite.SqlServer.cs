// This file contains auto-generated code.
// Generated from `ServiceStack.OrmLite.SqlServer, Version=6.0.0.0, Culture=neutral, PublicKeyToken=null`.
namespace ServiceStack
{
    namespace OrmLite
    {
        namespace SqlServer
        {
            namespace Converters
            {
                [System.AttributeUsage((System.AttributeTargets)4, AllowMultiple = false)]
                public class SqlJsonAttribute : System.Attribute
                {
                    public SqlJsonAttribute() => throw null;
                }
                public class SqlServerBoolConverter : ServiceStack.OrmLite.Converters.BoolConverter
                {
                    public override string ColumnDefinition { get => throw null; }
                    public SqlServerBoolConverter() => throw null;
                    public override System.Data.DbType DbType { get => throw null; }
                    public override object FromDbValue(System.Type fieldType, object value) => throw null;
                    public override object ToDbValue(System.Type fieldType, object value) => throw null;
                    public override string ToQuotedString(System.Type fieldType, object value) => throw null;
                }
                public class SqlServerByteArrayConverter : ServiceStack.OrmLite.Converters.ByteArrayConverter
                {
                    public override string ColumnDefinition { get => throw null; }
                    public SqlServerByteArrayConverter() => throw null;
                    public override string ToQuotedString(System.Type fieldType, object value) => throw null;
                }
                public class SqlServerDateTime2Converter : ServiceStack.OrmLite.SqlServer.Converters.SqlServerDateTimeConverter
                {
                    public override string ColumnDefinition { get => throw null; }
                    public SqlServerDateTime2Converter() => throw null;
                    public override System.Data.DbType DbType { get => throw null; }
                    public override object FromDbValue(System.Type fieldType, object value) => throw null;
                    public override string ToQuotedString(System.Type fieldType, object value) => throw null;
                }
                public class SqlServerDateTimeConverter : ServiceStack.OrmLite.Converters.DateTimeConverter
                {
                    public SqlServerDateTimeConverter() => throw null;
                    public override object FromDbValue(System.Type fieldType, object value) => throw null;
                    public override string ToQuotedString(System.Type fieldType, object value) => throw null;
                }
                public class SqlServerDecimalConverter : ServiceStack.OrmLite.Converters.DecimalConverter
                {
                    public SqlServerDecimalConverter() => throw null;
                }
                public class SqlServerDoubleConverter : ServiceStack.OrmLite.Converters.DoubleConverter
                {
                    public override string ColumnDefinition { get => throw null; }
                    public SqlServerDoubleConverter() => throw null;
                }
                public class SqlServerFloatConverter : ServiceStack.OrmLite.Converters.FloatConverter
                {
                    public override string ColumnDefinition { get => throw null; }
                    public SqlServerFloatConverter() => throw null;
                }
                public class SqlServerGuidConverter : ServiceStack.OrmLite.Converters.GuidConverter
                {
                    public override string ColumnDefinition { get => throw null; }
                    public SqlServerGuidConverter() => throw null;
                    public override string ToQuotedString(System.Type fieldType, object value) => throw null;
                }
                public class SqlServerJsonStringConverter : ServiceStack.OrmLite.SqlServer.Converters.SqlServerStringConverter
                {
                    public SqlServerJsonStringConverter() => throw null;
                    public override object FromDbValue(System.Type fieldType, object value) => throw null;
                    public override object ToDbValue(System.Type fieldType, object value) => throw null;
                }
                public class SqlServerRowVersionConverter : ServiceStack.OrmLite.Converters.RowVersionConverter
                {
                    public override string ColumnDefinition { get => throw null; }
                    public SqlServerRowVersionConverter() => throw null;
                }
                public class SqlServerSByteConverter : ServiceStack.OrmLite.Converters.SByteConverter
                {
                    public SqlServerSByteConverter() => throw null;
                    public override System.Data.DbType DbType { get => throw null; }
                }
                public class SqlServerStringConverter : ServiceStack.OrmLite.Converters.StringConverter
                {
                    public SqlServerStringConverter() => throw null;
                    public override string GetColumnDefinition(int? stringLength) => throw null;
                    public override void InitDbParam(System.Data.IDbDataParameter p, System.Type fieldType) => throw null;
                    public override string MaxColumnDefinition { get => throw null; }
                    public override int MaxVarCharLength { get => throw null; }
                }
                public class SqlServerTimeConverter : ServiceStack.OrmLite.OrmLiteConverter
                {
                    public override string ColumnDefinition { get => throw null; }
                    public SqlServerTimeConverter() => throw null;
                    public override System.Data.DbType DbType { get => throw null; }
                    public int? Precision { get => throw null; set { } }
                    public override object ToDbValue(System.Type fieldType, object value) => throw null;
                }
                public class SqlServerUInt16Converter : ServiceStack.OrmLite.Converters.UInt16Converter
                {
                    public SqlServerUInt16Converter() => throw null;
                    public override System.Data.DbType DbType { get => throw null; }
                }
                public class SqlServerUInt32Converter : ServiceStack.OrmLite.Converters.UInt32Converter
                {
                    public SqlServerUInt32Converter() => throw null;
                    public override System.Data.DbType DbType { get => throw null; }
                }
                public class SqlServerUInt64Converter : ServiceStack.OrmLite.Converters.UInt64Converter
                {
                    public SqlServerUInt64Converter() => throw null;
                    public override System.Data.DbType DbType { get => throw null; }
                }
            }
            public class SqlServer2008OrmLiteDialectProvider : ServiceStack.OrmLite.SqlServer.SqlServerOrmLiteDialectProvider
            {
                public SqlServer2008OrmLiteDialectProvider() => throw null;
                public static ServiceStack.OrmLite.SqlServer.SqlServer2008OrmLiteDialectProvider Instance;
                public override string SqlConcat(System.Collections.Generic.IEnumerable<object> args) => throw null;
            }
            public class SqlServer2012OrmLiteDialectProvider : ServiceStack.OrmLite.SqlServer.SqlServerOrmLiteDialectProvider
            {
                public override void AppendFieldCondition(System.Text.StringBuilder sqlFilter, ServiceStack.OrmLite.FieldDefinition fieldDef, System.Data.IDbCommand cmd) => throw null;
                public override void AppendNullFieldCondition(System.Text.StringBuilder sqlFilter, ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                public SqlServer2012OrmLiteDialectProvider() => throw null;
                public override bool DoesSequenceExist(System.Data.IDbCommand dbCmd, string sequence) => throw null;
                public override System.Threading.Tasks.Task<bool> DoesSequenceExistAsync(System.Data.IDbCommand dbCmd, string sequenceName, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                protected override string GetAutoIncrementDefinition(ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                public override string GetColumnDefinition(ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                public static ServiceStack.OrmLite.SqlServer.SqlServer2012OrmLiteDialectProvider Instance;
                public override System.Collections.Generic.List<string> SequenceList(System.Type tableType) => throw null;
                protected override bool ShouldSkipInsert(ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                protected override bool SupportsSequences(ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                public override string ToCreateSequenceStatement(System.Type tableType, string sequenceName) => throw null;
                public override System.Collections.Generic.List<string> ToCreateSequenceStatements(System.Type tableType) => throw null;
                public override string ToCreateTableStatement(System.Type tableType) => throw null;
                public override string ToSelectStatement(ServiceStack.OrmLite.QueryType queryType, ServiceStack.OrmLite.ModelDefinition modelDef, string selectExpression, string bodyExpression, string orderByExpression = default(string), int? offset = default(int?), int? rows = default(int?), System.Collections.Generic.ISet<string> tags = default(System.Collections.Generic.ISet<string>)) => throw null;
            }
            public class SqlServer2014OrmLiteDialectProvider : ServiceStack.OrmLite.SqlServer.SqlServer2012OrmLiteDialectProvider
            {
                public SqlServer2014OrmLiteDialectProvider() => throw null;
                public override string GetColumnDefinition(ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                public static ServiceStack.OrmLite.SqlServer.SqlServer2014OrmLiteDialectProvider Instance;
                public override string ToCreateTableStatement(System.Type tableType) => throw null;
            }
            public class SqlServer2016Expression<T> : ServiceStack.OrmLite.SqlServer.SqlServerExpression<T>
            {
                protected override string CreateInListSql(object quotedColName, System.Collections.Generic.List<object> values) => throw null;
                public SqlServer2016Expression(ServiceStack.OrmLite.IOrmLiteDialectProvider dialectProvider) : base(default(ServiceStack.OrmLite.IOrmLiteDialectProvider)) => throw null;
                protected override string JsonArrayItemDocument(string alias) => throw null;
                protected override string JsonArrayItemsFrom(object json, ServiceStack.OrmLite.SqlExpression<T>.JsonPathExpression path, string alias) => throw null;
                protected override object VisitIsJsonMethod(object json) => throw null;
                protected override object VisitJsonArrayContainsMethod(object json, ServiceStack.OrmLite.SqlExpression<T>.JsonPathExpression path, object value, System.Type valueType) => throw null;
                protected override object VisitJsonArrayItemValue(string alias, System.Type type) => throw null;
                protected override object VisitJsonArrayLengthMethod(object json, ServiceStack.OrmLite.SqlExpression<T>.JsonPathExpression path) => throw null;
                protected override object VisitJsonExistsMethod(object json, ServiceStack.OrmLite.SqlExpression<T>.JsonPathExpression path) => throw null;
                protected override object VisitJsonQueryMethod(object json, ServiceStack.OrmLite.SqlExpression<T>.JsonPathExpression path, System.Type returnType) => throw null;
                protected override object VisitJsonTypeMethod(object json, ServiceStack.OrmLite.SqlExpression<T>.JsonPathExpression path) => throw null;
                protected override object VisitJsonValueMethod(object json, ServiceStack.OrmLite.SqlExpression<T>.JsonPathExpression path, System.Type returnType) => throw null;
                protected override object VisitSqlMethodCall(System.Linq.Expressions.MethodCallExpression m) => throw null;
            }
            public class SqlServer2016OrmLiteDialectProvider : ServiceStack.OrmLite.SqlServer.SqlServer2014OrmLiteDialectProvider
            {
                public SqlServer2016OrmLiteDialectProvider() => throw null;
                public static ServiceStack.OrmLite.SqlServer.SqlServer2016OrmLiteDialectProvider Instance;
                public override ServiceStack.OrmLite.SqlExpression<T> SqlExpression<T>() => throw null;
            }
            public class SqlServer2017OrmLiteDialectProvider : ServiceStack.OrmLite.SqlServer.SqlServer2016OrmLiteDialectProvider
            {
                public SqlServer2017OrmLiteDialectProvider() => throw null;
                public static ServiceStack.OrmLite.SqlServer.SqlServer2017OrmLiteDialectProvider Instance;
            }
            public class SqlServer2019OrmLiteDialectProvider : ServiceStack.OrmLite.SqlServer.SqlServer2017OrmLiteDialectProvider
            {
                public SqlServer2019OrmLiteDialectProvider() => throw null;
                public static ServiceStack.OrmLite.SqlServer.SqlServer2019OrmLiteDialectProvider Instance;
            }
            public class SqlServer2022OrmLiteDialectProvider : ServiceStack.OrmLite.SqlServer.SqlServer2019OrmLiteDialectProvider
            {
                public SqlServer2022OrmLiteDialectProvider() => throw null;
                public static ServiceStack.OrmLite.SqlServer.SqlServer2022OrmLiteDialectProvider Instance;
            }
            public class SqlServerExpression<T> : ServiceStack.OrmLite.SqlExpression<T>
            {
                protected override void ConvertToPlaceholderAndParameter(ref object right) => throw null;
                public SqlServerExpression(ServiceStack.OrmLite.IOrmLiteDialectProvider dialectProvider) : base(default(ServiceStack.OrmLite.IOrmLiteDialectProvider)) => throw null;
                protected override string GetCoalesceExpression(System.Linq.Expressions.BinaryExpression b, object left, object right) => throw null;
                protected override string GetModExpression(System.Linq.Expressions.BinaryExpression b, object left, object right) => throw null;
                public override string GetSubstringSql(object quotedColumn, int startIndex, int? length = default(int?)) => throw null;
                public override void PrepareUpdateStatement(System.Data.IDbCommand dbCmd, T item, bool excludeDefaults = default(bool)) => throw null;
                public override string ToDeleteRowStatement() => throw null;
                protected override ServiceStack.OrmLite.PartialSqlString ToLengthPartialString(object arg) => throw null;
                protected override string ToUpdateFromStatement(System.Collections.Generic.List<System.Collections.Generic.KeyValuePair<ServiceStack.OrmLite.FieldDefinition, string>> values) => throw null;
                protected override void VisitFilter(string operand, object originalLeft, object originalRight, ref object left, ref object right) => throw null;
                protected override string WithRecursiveKeyword { get => throw null; }
            }
            public class SqlServerOrmLiteDialectProvider : ServiceStack.OrmLite.OrmLiteDialectProviderBase<ServiceStack.OrmLite.SqlServer.SqlServerOrmLiteDialectProvider>
            {
                public override void BulkInsert<T>(System.Data.IDbConnection db, System.Collections.Generic.IEnumerable<T> objs, ServiceStack.OrmLite.BulkInsertConfig config = default(ServiceStack.OrmLite.BulkInsertConfig)) => throw null;
                public override System.Threading.Tasks.Task BulkInsertAsync<T>(System.Data.IDbConnection db, System.Collections.Generic.IEnumerable<T> objs, ServiceStack.OrmLite.BulkInsertConfig config = default(ServiceStack.OrmLite.BulkInsertConfig), System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                protected override void BulkLoad<T>(System.Data.IDbConnection db, string quotedTable, System.Collections.Generic.List<ServiceStack.OrmLite.FieldDefinition> fieldDefs, System.Collections.Generic.IEnumerable<T> rows, ServiceStack.OrmLite.BulkInsertConfig config) => throw null;
                protected override System.Threading.Tasks.Task BulkLoadAsync<T>(System.Data.IDbConnection db, string quotedTable, System.Collections.Generic.List<ServiceStack.OrmLite.FieldDefinition> fieldDefs, System.Collections.Generic.IEnumerable<T> rows, ServiceStack.OrmLite.BulkInsertConfig config, System.Threading.CancellationToken token) => throw null;
                public static System.Collections.Generic.HashSet<int> ConnectionLostErrors { get => throw null; }
                public override System.Data.IDbConnection CreateConnection(string connectionString, System.Collections.Generic.Dictionary<string, string> options) => throw null;
                public override System.Data.IDbDataParameter CreateParam() => throw null;
                public SqlServerOrmLiteDialectProvider() => throw null;
                public System.Collections.Generic.Dictionary<string, string> DateFormatMap;
                public override void DisableForeignKeysCheck(System.Data.IDbCommand cmd) => throw null;
                public override System.Threading.Tasks.Task DisableForeignKeysCheckAsync(System.Data.IDbCommand cmd, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                public override void DisableIdentityInsert<T>(System.Data.IDbCommand cmd) => throw null;
                public override System.Threading.Tasks.Task DisableIdentityInsertAsync<T>(System.Data.IDbCommand cmd, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                public override bool DoesColumnExist(System.Data.IDbConnection db, string columnName, ServiceStack.OrmLite.TableRef tableRef) => throw null;
                public override System.Threading.Tasks.Task<bool> DoesColumnExistAsync(System.Data.IDbConnection db, string columnName, ServiceStack.OrmLite.TableRef tableRef, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                public override bool DoesSchemaExist(System.Data.IDbCommand dbCmd, string schemaName) => throw null;
                public override System.Threading.Tasks.Task<bool> DoesSchemaExistAsync(System.Data.IDbCommand dbCmd, string schemaName, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                public override bool DoesTableExist(System.Data.IDbCommand dbCmd, ServiceStack.OrmLite.TableRef tableRef) => throw null;
                public override System.Threading.Tasks.Task<bool> DoesTableExistAsync(System.Data.IDbCommand dbCmd, ServiceStack.OrmLite.TableRef tableRef, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                public override void EnableForeignKeysCheck(System.Data.IDbCommand cmd) => throw null;
                public override System.Threading.Tasks.Task EnableForeignKeysCheckAsync(System.Data.IDbCommand cmd, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                public override void EnableIdentityInsert<T>(System.Data.IDbCommand cmd) => throw null;
                public override System.Threading.Tasks.Task EnableIdentityInsertAsync<T>(System.Data.IDbCommand cmd, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                public override System.Threading.Tasks.Task<int> ExecuteNonQueryAsync(System.Data.IDbCommand cmd, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                public override System.Threading.Tasks.Task<System.Data.IDataReader> ExecuteReaderAsync(System.Data.IDbCommand cmd, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                public override System.Threading.Tasks.Task<object> ExecuteScalarAsync(System.Data.IDbCommand cmd, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                public const string FullTextCatalog = default;
                public override bool FullTextMatchesEachTerm { get => throw null; }
                public override string GetAutoIdDefaultValue(ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                protected virtual string GetAutoIncrementDefinition(ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                protected override string GetBulkStagingTableName(string name) => throw null;
                public override System.Collections.Generic.List<ServiceStack.OrmLite.CheckConstraintSchema> GetCheckConstraints(System.Data.IDbConnection db, string quotedTable) => throw null;
                public override System.Collections.Generic.Dictionary<string, string> GetColumnDefaults(System.Data.IDbConnection db, string quotedTable) => throw null;
                public override string GetColumnDefinition(ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                public override string GetDropForeignKeyConstraints(ServiceStack.OrmLite.ModelDefinition modelDef) => throw null;
                public override string GetForeignKeyOnDeleteClause(ServiceStack.OrmLite.ForeignKeyConstraint foreignKey) => throw null;
                public override string GetForeignKeyOnUpdateClause(ServiceStack.OrmLite.ForeignKeyConstraint foreignKey) => throw null;
                public override string GetForUpdateClause(string lockTable, bool skipLocked) => throw null;
                public override string GetForUpdateTableHint(bool skipLocked) => throw null;
                protected override string GetGeneratedColumnDefinition(ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                public override string GetLoadChildrenSubSelect<From>(ServiceStack.OrmLite.SqlExpression<From> expr) => throw null;
                public override System.Collections.Generic.List<string> GetModelIndexConditions(System.Data.IDbConnection db, System.Collections.Generic.List<ServiceStack.OrmLite.FieldDefinition> fieldDefs, System.Collections.Generic.List<ServiceStack.OrmLite.IndexSchema> indexes) => throw null;
                public override string GetQuotedValue(string paramValue) => throw null;
                public override System.Collections.Generic.List<string> GetSchemas(System.Data.IDbCommand dbCmd) => throw null;
                public override System.Collections.Generic.Dictionary<string, System.Collections.Generic.List<string>> GetSchemaTables(System.Data.IDbCommand dbCmd) => throw null;
                protected override string GetSystemTimeColumnDefinition(ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                public override System.Collections.Generic.List<ServiceStack.OrmLite.ForeignKeySchema> GetTableForeignKeys(System.Data.IDbConnection db, ServiceStack.OrmLite.TableRef tableRef) => throw null;
                public override System.Collections.Generic.List<ServiceStack.OrmLite.IndexSchema> GetTableIndexes(System.Data.IDbConnection db, ServiceStack.OrmLite.TableRef tableRef) => throw null;
                public override System.Collections.Generic.List<string> GetTableIndexNames(System.Data.IDbConnection db, ServiceStack.OrmLite.TableRef tableRef) => throw null;
                public override ServiceStack.OrmLite.TransientError GetTransientError(System.Exception ex) => throw null;
                public override string GetVectorColumnDefinition(int dimensions) => throw null;
                public override string GetVectorColumnDefinition(int dimensions, ServiceStack.DataAnnotations.VectorPrecision precision) => throw null;
                public override bool HasFullTextIndex(System.Data.IDbConnection db, ServiceStack.OrmLite.ModelDefinition modelDef) => throw null;
                public override bool HasInsertReturnValues(ServiceStack.OrmLite.ModelDefinition modelDef) => throw null;
                public override void InitConnection(System.Data.IDbConnection dbConn) => throw null;
                public static ServiceStack.OrmLite.SqlServer.SqlServerOrmLiteDialectProvider Instance;
                public override bool IsFullTextIndexUpToDate(System.Data.IDbConnection db, ServiceStack.OrmLite.ModelDefinition modelDef) => throw null;
                public override ServiceStack.OrmLite.DbKind Kind { get => throw null; }
                public static System.Collections.Generic.HashSet<int> NotAppliedErrors { get => throw null; }
                public override System.Threading.Tasks.Task OpenAsync(System.Data.IDbConnection db, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                public override void PrepareInsertRowStatement<T>(System.Data.IDbCommand dbCmd, System.Collections.Generic.Dictionary<string, object> args) => throw null;
                public override void PrepareParameterizedInsertStatement<T>(System.Data.IDbCommand cmd, System.Collections.Generic.ICollection<string> insertFields = default(System.Collections.Generic.ICollection<string>), System.Func<ServiceStack.OrmLite.FieldDefinition, bool> shouldInclude = default(System.Func<ServiceStack.OrmLite.FieldDefinition, bool>)) => throw null;
                public override void PrepareParameterizedUpsertStatement<T>(System.Data.IDbCommand cmd, System.Collections.Generic.ICollection<string> insertFields = default(System.Collections.Generic.ICollection<string>), System.Collections.Generic.ICollection<string> updateOnly = default(System.Collections.Generic.ICollection<string>)) => throw null;
                public override System.Threading.Tasks.Task<bool> ReadAsync(System.Data.IDataReader reader, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                public override System.Threading.Tasks.Task<System.Collections.Generic.List<T>> ReaderEach<T>(System.Data.IDataReader reader, System.Func<T> fn, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                public override System.Threading.Tasks.Task<Return> ReaderEach<Return>(System.Data.IDataReader reader, System.Action fn, Return source, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                public override System.Threading.Tasks.Task<T> ReaderRead<T>(System.Data.IDataReader reader, System.Func<T> fn, System.Threading.CancellationToken token = default(System.Threading.CancellationToken)) => throw null;
                protected string Sequence(string schema, string sequence) => throw null;
                protected virtual bool ShouldReturnOnInsert(ServiceStack.OrmLite.ModelDefinition modelDef, ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                protected override bool ShouldSkipInsert(ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                public override string SqlBool(bool value) => throw null;
                public override string SqlCast(object fieldOrValue, string castAs) => throw null;
                public override string SqlCurrency(string fieldOrValue, string currencySymbol) => throw null;
                public override string SqlDateFormat(string quotedColumn, string format) => throw null;
                public override ServiceStack.OrmLite.SqlExpression<T> SqlExpression<T>() => throw null;
                public override string SqlLimit(int? offset = default(int?), int? rows = default(int?)) => throw null;
                public override string SqlRandom { get => throw null; }
                protected static string SqlTop(string sql, int take, string selectType = default(string)) => throw null;
                public override bool SupportsAsync { get => throw null; }
                public override bool SupportsFullTextSearch(System.Data.IDbConnection db) => throw null;
                protected override bool SupportsIndexInclude { get => throw null; }
                protected virtual bool SupportsSequences(ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                public override bool SupportsSystemVersioning { get => throw null; }
                public override bool SupportsUpsert { get => throw null; }
                public override string ToAddColumnStatement(ServiceStack.OrmLite.TableRef tableRef, ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                public override string ToAlterColumnDefaultStatement(ServiceStack.OrmLite.TableRef tableRef, ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                public override string ToAlterColumnStatement(ServiceStack.OrmLite.TableRef tableRef, ServiceStack.OrmLite.FieldDefinition fieldDef) => throw null;
                protected override string ToBulkUpsertStatement(ServiceStack.OrmLite.ModelDefinition modelDef, string stagingTable, System.Collections.Generic.List<ServiceStack.OrmLite.FieldDefinition> insertFieldDefs, System.Collections.Generic.List<ServiceStack.OrmLite.FieldDefinition> updateFieldDefs) => throw null;
                public override string ToChangeColumnNameStatement(ServiceStack.OrmLite.TableRef tableRef, ServiceStack.OrmLite.FieldDefinition fieldDef, string oldColumn) => throw null;
                protected override string ToCreateBulkStagingTableStatement(ServiceStack.OrmLite.ModelDefinition modelDef, string stagingTable, System.Collections.Generic.List<ServiceStack.OrmLite.FieldDefinition> fieldDefs) => throw null;
                public override System.Collections.Generic.List<string> ToCreateCommentStatements(System.Type tableType) => throw null;
                public override System.Collections.Generic.List<string> ToCreateFullTextIndexStatements(ServiceStack.OrmLite.ModelDefinition modelDef) => throw null;
                public override string ToCreateSavePoint(string name) => throw null;
                public override string ToCreateSchemaStatement(string schemaName) => throw null;
                protected override string ToCreateTempTableStatement(string tempTable, string columnDefinitions) => throw null;
                public override string ToDropConstraintStatement(ServiceStack.OrmLite.TableRef tableRef, string constraintName) => throw null;
                public override System.Collections.Generic.List<string> ToDropFullTextIndexStatements(ServiceStack.OrmLite.ModelDefinition modelDef) => throw null;
                public override string ToDropIndexStatement<T>(string indexName) => throw null;
                public override string ToDropTableStatement(ServiceStack.OrmLite.ModelDefinition modelDef) => throw null;
                public override ServiceStack.OrmLite.ExplainQuery ToExplainQuery(System.Data.IDbConnection db, string sql, bool analyze) => throw null;
                public override string ToFullTextMatch(ServiceStack.OrmLite.FullTextColumns columns, System.Collections.Generic.List<string> parameters) => throw null;
                public override string ToFullTextRank(ServiceStack.OrmLite.FullTextColumns columns, System.Collections.Generic.List<string> parameters) => throw null;
                public override System.Collections.Generic.List<string> ToFullTextSearch(System.Collections.Generic.List<ServiceStack.OrmLite.FullTextTerm> terms) => throw null;
                public override string ToInsertRowStatement(System.Data.IDbCommand cmd, object objWithProperties, System.Collections.Generic.ICollection<string> insertFields = default(System.Collections.Generic.ICollection<string>)) => throw null;
                public override string ToReleaseSavePoint(string name) => throw null;
                public override string ToRenameColumnStatement(ServiceStack.OrmLite.TableRef tableRef, string oldColumn, string newColumn) => throw null;
                public override string ToReturningStatement(string sql, ServiceStack.OrmLite.ModelDefinition modelDef, bool isDelete, System.Collections.Generic.ICollection<ServiceStack.OrmLite.FieldDefinition> returnFields = default(System.Collections.Generic.ICollection<ServiceStack.OrmLite.FieldDefinition>)) => throw null;
                public override string ToRollbackSavePoint(string name) => throw null;
                public override string ToSelectStatement(ServiceStack.OrmLite.QueryType queryType, ServiceStack.OrmLite.ModelDefinition modelDef, string selectExpression, string bodyExpression, string orderByExpression = default(string), int? offset = default(int?), int? rows = default(int?), System.Collections.Generic.ISet<string> tags = default(System.Collections.Generic.ISet<string>)) => throw null;
                public override System.DateTime ToSystemTime(System.DateTime time) => throw null;
                protected override string ToSystemVersionedTableStatement(ServiceStack.OrmLite.ModelDefinition modelDef, string createTableSql) => throw null;
                public override string ToTableNamesStatement(string schema) => throw null;
                public override string ToTableNamesWithRowCountsStatement(bool live, string schema) => throw null;
                public override string ToUpsertReturningStatement(string sql, ServiceStack.OrmLite.ModelDefinition modelDef, System.Collections.Generic.ICollection<ServiceStack.OrmLite.FieldDefinition> returnFields = default(System.Collections.Generic.ICollection<ServiceStack.OrmLite.FieldDefinition>)) => throw null;
                public override string ToVectorDistance(ServiceStack.DataAnnotations.VectorDistance distance, string vector, string other) => throw null;
                public override string ToVectorParam(string param, int dimensions) => throw null;
                public override string ToVectorParam(string param, int dimensions, ServiceStack.DataAnnotations.VectorPrecision precision) => throw null;
                protected System.Data.Common.DbConnection Unwrap(System.Data.IDbConnection db) => throw null;
                protected System.Data.Common.DbCommand Unwrap(System.Data.IDbCommand cmd) => throw null;
                protected System.Data.Common.DbDataReader Unwrap(System.Data.IDataReader reader) => throw null;
                public static string UseAliasesOrStripTablePrefixes(string selectExpression) => throw null;
            }
            public class SqlServerTableHint
            {
                public SqlServerTableHint() => throw null;
                public static ServiceStack.OrmLite.JoinFormatDelegate NoLock;
                public static ServiceStack.OrmLite.JoinFormatDelegate ReadCommitted;
                public static ServiceStack.OrmLite.JoinFormatDelegate ReadPast;
                public static ServiceStack.OrmLite.JoinFormatDelegate ReadUncommitted;
                public static ServiceStack.OrmLite.JoinFormatDelegate RepeatableRead;
                public static ServiceStack.OrmLite.JoinFormatDelegate Serializable;
            }
        }
        public static class SqlServer2008Dialect
        {
            public static ServiceStack.OrmLite.SqlServer.SqlServer2008OrmLiteDialectProvider Instance { get => throw null; }
            public static ServiceStack.OrmLite.IOrmLiteDialectProvider Provider { get => throw null; }
        }
        public static class SqlServer2012Dialect
        {
            public static ServiceStack.OrmLite.SqlServer.SqlServer2012OrmLiteDialectProvider Instance { get => throw null; }
            public static ServiceStack.OrmLite.IOrmLiteDialectProvider Provider { get => throw null; }
        }
        public static class SqlServer2014Dialect
        {
            public static ServiceStack.OrmLite.SqlServer.SqlServer2014OrmLiteDialectProvider Instance { get => throw null; }
            public static ServiceStack.OrmLite.IOrmLiteDialectProvider Provider { get => throw null; }
        }
        public static class SqlServer2016Dialect
        {
            public static ServiceStack.OrmLite.SqlServer.SqlServer2016OrmLiteDialectProvider Instance { get => throw null; }
            public static ServiceStack.OrmLite.IOrmLiteDialectProvider Provider { get => throw null; }
        }
        public static class SqlServer2017Dialect
        {
            public static ServiceStack.OrmLite.SqlServer.SqlServer2017OrmLiteDialectProvider Instance { get => throw null; }
            public static ServiceStack.OrmLite.IOrmLiteDialectProvider Provider { get => throw null; }
        }
        public static class SqlServer2019Dialect
        {
            public static ServiceStack.OrmLite.SqlServer.SqlServer2019OrmLiteDialectProvider Instance { get => throw null; }
            public static ServiceStack.OrmLite.IOrmLiteDialectProvider Provider { get => throw null; }
        }
        public static class SqlServer2022Dialect
        {
            public static ServiceStack.OrmLite.SqlServer.SqlServer2022OrmLiteDialectProvider Instance { get => throw null; }
            public static ServiceStack.OrmLite.IOrmLiteDialectProvider Provider { get => throw null; }
        }
        public static class SqlServerConfiguration
        {
            public static ServiceStack.OrmLite.OrmLiteConfigurationBuilder AddSqlServer(this ServiceStack.OrmLite.OrmLiteConfigurationBuilder builder, string namedConnection, string connectionString, System.Action<ServiceStack.OrmLite.SqlServer.SqlServer2022OrmLiteDialectProvider> configure = default(System.Action<ServiceStack.OrmLite.SqlServer.SqlServer2022OrmLiteDialectProvider>)) => throw null;
            public static ServiceStack.OrmLite.OrmLiteConfigurationBuilder AddSqlServer<TVersion>(this ServiceStack.OrmLite.OrmLiteConfigurationBuilder builder, string namedConnection, string connectionString, System.Action<TVersion> configure = default(System.Action<TVersion>)) where TVersion : ServiceStack.OrmLite.SqlServer.SqlServerOrmLiteDialectProvider, new() => throw null;
            public static ServiceStack.OrmLite.SqlServer.SqlServerOrmLiteDialectProvider Configure(ServiceStack.OrmLite.SqlServer.SqlServerOrmLiteDialectProvider dialect) => throw null;
            public static ServiceStack.OrmLite.SqlServer.SqlServer2022OrmLiteDialectProvider UseSqlServer(this ServiceStack.OrmLite.OrmLiteConfigOptions config, string connectionString, System.Action<ServiceStack.OrmLite.SqlServer.SqlServer2022OrmLiteDialectProvider> configure = default(System.Action<ServiceStack.OrmLite.SqlServer.SqlServer2022OrmLiteDialectProvider>)) => throw null;
            public static TVersion UseSqlServer<TVersion>(this ServiceStack.OrmLite.OrmLiteConfigOptions config, string connectionString, System.Action<TVersion> configure = default(System.Action<TVersion>)) where TVersion : ServiceStack.OrmLite.SqlServer.SqlServerOrmLiteDialectProvider, new() => throw null;
        }
        public static class SqlServerDialect
        {
            public static ServiceStack.OrmLite.SqlServer.SqlServerOrmLiteDialectProvider Instance { get => throw null; }
            public static ServiceStack.OrmLite.IOrmLiteDialectProvider Provider { get => throw null; }
        }
    }
}
