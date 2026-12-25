# Independent synthetic records and actual Sandhill analyses, not the
# planner's balanced shortcut. First visit observed, one or more gaps later.
source("crates/daemon/assets/quick/stats.R")
source("crates/daemon/assets/quick/sample-visits.R")
set.seed(1845)
B <- 2000L
n <- 20L
for(pattern in c("complete","miss","drop","null")) {
  result <- replicate(B,{
    change <- if(pattern=="null") c(0,0,0) else c(0,5,10)
    x <- matrix(rnorm(6*n),2*n)%*%chol(50*(diag(3)+1))
    x <- x+outer(rep(0:1,each=n),change)
    if(pattern %in% c("miss","drop")) {
      x[sample(2*n,4),2] <- NA
      x[if(pattern=="drop") is.na(x[,2]) else sample(2*n,4),3] <- NA
    }
    d <- data.frame(value=c(x),row=rep(LETTERS[1:3],each=2*n),
                    group=rep(c("X","Y"),each=n),rep=seq_len(2*n))
    fit <- sandhill_stats$two_way(d,list(repeat_is="subject",compare="control",inside="rows",correction="holm"))
    p <- c(fit$overall$p[1],fit$comparisons$p_across[3])
    stopifnot(length(p)==2)
    c(p<=.05,abs(p-c(visit_fit(x,0),visit_fit(x,3))))
  })
  cat(pattern,"pace, day 14",rowMeans(result[1:2,]),"largest discrepancy",max(result[3:4,]),"\n")
  stopifnot(max(result[3:4,])<1e-6)
  if(pattern=="complete") stopifnot(abs(mean(result[1,])-.8012)<.035)
}
# Check the null more precisely with the balanced design's independent
# contrasts. Use actual individual observations, not the planner's draws.
set.seed(1846)
B <- 100000L
x <- matrix(rnorm(B*40*3),B*40,3)%*%chol(50*(diag(3)+1))
# Transform to two orthogonal changes. The interaction compares the
# groups' mean changes, studentised with pooled residual change variance.
u <- matrix((x[,1]-x[,2])/sqrt(2),B)
v <- matrix((x[,1]+x[,2]-2*x[,3])/sqrt(6),B)
w <- matrix(rowSums(x)/sqrt(3),B)
parts <- function(x) {
  a <- x[,1:20]
  b <- x[,21:40]
  list(num=10*(rowMeans(a)-rowMeans(b))^2,
       den=rowSums((a-rowMeans(a))^2+(b-rowMeans(b))^2))
}
x1 <- parts(u)
x2 <- parts(v)
x3 <- parts(w)
within <- x1$den+x2$den
variance <- pmin(within/76,(within+x3$den)/114)
p <- pf((x1$num+x2$num)/(2*variance),2,76,lower.tail=FALSE)
cat("Balanced null, 100000 studies",mean(p<=.05),"\n")
stopifnot(abs(mean(p<=.05)-.05)<.003)
